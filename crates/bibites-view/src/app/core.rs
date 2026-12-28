use super::*;

impl App {
    /// Creates the app for `loaded` (logical-pixel `viewport`).
    ///
    /// The default camera frames the bibite population (see
    /// [`App::fit_bibites`]) rather than the whole world: real scenarios can be
    /// tens of thousands of units wide, where a full-world fit makes bibites
    /// sub-pixel dots.
    #[must_use]
    pub fn new(loaded: LoadedWorld, viewport: Vec2, assets: Option<GameAssets>) -> Self {
        let viewport = Vec2::new(viewport.x.max(1.0), viewport.y.max(1.0));
        let seed = loaded.world.seed;
        let camera = bibite_view_camera(&loaded.world, viewport);
        let mut loaded = loaded;
        let hud = HudInfo::collect(&mut loaded.world);
        let tail_states = initial_tail_states(&loaded.world);
        let graphs_curves = loaded
            .world
            .data_logger
            .groups
            .iter()
            .map(|group| vec![true; group.streams.len()])
            .collect();
        // The real game starts with its grid disabled (`UserSettings.ShowGrid`
        // default = false); keep the viewer's grid off in game-asset mode so
        // reference comparisons are 1:1.
        let scene_options = SceneOptions {
            grid: false,
            ..SceneOptions::default()
        };
        Self {
            world: loaded.world,
            camera,
            scene: Scene::new(),
            label: loaded.label,
            seed,
            paused: false,
            speed: 1.0,
            engine_fraction: 1.0,
            slow_motion: SlowMotionMode::Constant,
            slow_motion_cli: None,
            last_tick_secs: 0.0,
            tick_cost: 0.0,
            #[cfg(test)]
            model_tick_secs: None,
            overlap_ticks: false,
            tick_worker: None,
            ticks_in_flight: false,
            world_husk: None,
            ticks_deferred: false,
            frame_started: None,
            joined_ticks: 0,
            overlap_dispatched: None,
            overlap_hidden: 0.0,
            overlap_stalled_run: 0,
            overlap_started_wall: 0.0,
            frame_pace: pacing::FramePace::default(),
            worker_counted_at: 0.0,
            overlap_wait_secs: 0.0,
            overlap_batches: 0,
            govern_since: 0.0,
            overlap_tick_secs: 0.0,
            ui_before_dispatch: 0.0,
            #[cfg(test)]
            model_beside_secs: None,
            sim: None,
            world_away: false,
            light_streak: 0,
            snapshot: None,
            sim_ticks_seen: 0,
            sim_steps_seen: 0,
            autopan_owed: 0,
            world_wanted: false,
            sim_ticks: 0,
            selected: None,
            hud,
            selection: None,
            fps: 0,
            time_keeper: crate::time_keeper::TimeKeeper::new(0.0),
            wall_time: 0.0,
            view_mode: ViewMode::Bibites,
            scene_options,
            show_hud: true,
            inspector_tab: InspectorTab::Stats,
            inspector_open: false,
            expanded_brain: None,
            expanded_graph: crate::expanded_brain::GraphType::Linear,
            expanded_pan: [0.0, 0.0],
            expanded_settings_open: false,
            achievements: crate::achievements::Achievements::default(),
            undo: UndoStack::new(),
            undo_drag: None,
            tag_edit: None,
            typed: String::new(),
            clipboard_in: None,
            clipboard_out: None,
            pending_url: None,
            template_pick: None,
            placer: None,
            placer_options: bibites_core::settings::BibiteSpawn::game_defaults(),
            placer_pause: None,
            tag_edit_is_placer: false,
            save_dialog: None,
            scenario_saver: None,
            save_as_template: false,
            format_bibite_json: false,
            other_data_roots: Vec::new(),
            user_settings_path: None,
            template_names: std::cell::OnceCell::new(),
            reselect: None,
            reselect_tag: None,
            ctrl_held: false,
            shift_held: false,
            information: crate::information_panel::InfoState::default(),
            reselect_timer: None,
            corpse_listener: false,
            reselect_on_corpses: true,
            reselection_delay: 5.0,
            allow_arrow_keys: true,
            interaction: UiInteraction::default(),
            panels: crate::menu::PanelState::default(),
            tool: crate::ui::ToolKind::Inspect,
            selected_tool: None,
            selected_zone: None,
            open_zone_editor_on_select: true,
            zone_name_edit: None,
            spawn_tag_edit: None,
            animator: crate::animator_session::Session::default(),
            value_edit: None,
            edit_caret: crate::text_field::Caret::default(),
            edit_caret_owner: 0,
            suppress_history: false,
            autopan: crate::autopanner::AutoPanner::new(crate::autopanner::MIN_WAIT),
            autopan_rng: 0x9E37_79B9_7F4A_7C15,
            selected_autopan: false,
            zone_preview_open: false,
            tool_panel_open: false,
            tool_drag: None,
            pellet_drag: None,
            tooltip: crate::tooltip::State::default(),
            cursor: Vec2::ZERO,
            toolbar: [HoverPanel::default(); 3],
            lineage_gate_popup: false,
            storage: StoragePaths::default_local(),
            last_action: String::new(),
            tool_settings: ToolSettings::default(),
            confirm_dialog: None,
            error_popups: Vec::new(),
            bar_hover: crate::biology_popups::BarHover::default(),
            confirm_do_not_show: false,
            warnings_off: std::collections::BTreeSet::new(),
            tag_draft: String::new(),
            selected_egg: None,
            egg_tag_draft: String::new(),
            save_entries: Vec::new(),
            save_panel: None,
            pointer_down: false,
            save_selected: 0,
            dropdown: None,
            dropdown_open: None,
            click_rect: [0.0; 4],
            editor_settings: None,
            editor_dirty: false,
            source_scenario: None,
            editor_genome: None,
            editor_gene: 0,
            editor_gene_page: 0,
            editor_brain: None,
            editor_node: 0,
            editor_prev_node: 0,
            editor_validation: String::new(),
            editor_anchors: std::collections::BTreeMap::new(),
            challenge: None,
            challenge_setup: None,
            challenge_end_pause: None,
            challenge_params: None,
            challenge_draft: None,
            challenge_timer_index: 4,
            challenge_star_indices: [2, 2, 2],
            workshop: Vec::new(),
            challenge_scenarios: Vec::new(),
            champion_templates: Vec::new(),
            challenge_scenario_selected: 0,
            champion_selected: 0,
            workshop_selected: 0,
            list_scroll: 0,
            workshop_name_draft: String::new(),
            hotkey_listening: None,
            challenge_high: None,
            challenge_record: None,
            challenge_end_shown: false,
            prefs: bibites_io::storage::load_user_preferences(&StoragePaths::default_local())
                .unwrap_or_default(),
            settings_page: 0,
            lineage: None,
            lineage_selected: None,
            lineage_view: crate::lineage_view::View::default(),
            lineage_right_was_down: false,
            lineage_raw: None,
            lineage_settings_open: false,
            lineage_settings_scroll: 0.0,
            lineage_settings_grab: None,
            lineage_options: None,
            lineage_species: Vec::new(),
            species_selected: 0,
            lineage_tab: 0,
            species_info: None,
            species_ui: crate::species_panel::State::default(),
            species_compared: None,
            position_value: 0,
            position: None,
            position_drag: None,
            brain: None,
            brain_holder_width: crate::brain_layout::START_HOLDER_WIDTH,
            brain_anchors: crate::species_panel::brain::Anchors::new(),
            brain_drag: None,
            show_brain_differences: false,
            sort_energy_details: false,
            brain_sorts: 0,
            inspector_brain: None,
            inspector_holder_width: crate::inspector_brain::START_HOLDER_WIDTH,
            inspector_brain_drag: None,
            graphs_stream: 0,
            graphs_curves,
            graphs_legend_open: false,
            bibite_editor: None,
            library_refill: None,
            graphs_genes: false,
            graphs_gene: crate::gene_analysis::DEFAULT_GENE,
            graphs_gene_time: -1,
            graphs_gene_drag: None,
            graphs_scale: 0,
            escape_pause: None,
            genes_scroll: 0,
            show_ruler: true,
            show_status_bars: false,
            status_bar_scale: 1.0,
            allow_easter_eggs: false,
            easter_eggs_period: 500_000,
            show_targets: false,
            ruler_target: 100.0,
            ruler_scale: 100.0,
            pellet_last_placement: None,
            ui_rng: 0x9E37_79B9_7F4A_7C15,
            pan_last: None,
            gradual_input: Vec2::ZERO,
            camera_speed_scale: 1.0,
            scroll_drag_start_y: 0.0,
            autosave_progress: 0.0,
            autosave_timing: None,
            autosave_result: None,
            panel_pause: None,
            include_autosaves: false,
            assets,
            previews: crate::preview::PreviewCache::default(),
            procedural_size: crate::preview::ProceduralSize::Both,
            tail_states,
            zoom_target: None,
            zoom_anchor: Vec2::ZERO,
            quit: false,
            return_to_menu: false,
            dyn_panel: crate::dyn_panel::DynState::default(),
            speed_drag: None,
            slider_grab: 0.0,
            slider_press_x: None,
            tps_defaults: [40, 2, 2, 10, 5],
            accumulator: 0.0,
            hud_timer: 0.0,
            drag: None,
            multi: None,
            selection_radius: crate::selection::DEFAULT_SELECTION_RADIUS,
            follow_selected: false,
        }
    }

    /// Updates the viewport size (window resize / DPI change).
    ///
    /// When the camera is in an automatic fit mode (the default) it is re-fitted
    /// for the new aspect ratio; a manual centre/zoom is preserved.
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        let screen = Vec2::new(width.max(1.0), height.max(1.0));
        if (self.camera.screen - screen).length_sq() < 1e-6 {
            return;
        }
        if self.view_mode != ViewMode::Manual {
            // Fitting the view to the bibites or the world reads the world.
            self.ensure_world_home();
        }
        // The game's camera is orthographic: `orthographicSize` (half the window's height, in world units) stays when the window changes size, so a
        // taller window (fullscreen, a resize) shows the same part of the world bigger. The zoom here is pixels per unit: it follows the height.
        let previous_height = self.camera.screen.y;
        self.camera.set_screen(screen);
        match self.view_mode {
            ViewMode::Bibites => self.fit_bibites(),
            ViewMode::World => self.fit_world(),
            ViewMode::Manual => {
                if previous_height > 0.0 {
                    let ratio = screen.y / previous_height;
                    self.camera.zoom =
                        (self.camera.zoom * ratio).clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM);
                    self.zoom_target = self
                        .zoom_target
                        .map(|target| (target * ratio).clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM));
                }
            }
        }
    }

    /// Fits the whole world into the current viewport (`F`).
    pub fn fit_world(&mut self) {
        self.camera = Camera::fit(
            self.world.bounds.min(),
            self.world.bounds.max(),
            self.camera.screen,
            VIEW_MARGIN_PX,
        );
        self.view_mode = ViewMode::World;
    }

    /// Frames the living bibites with a readable margin (`B`, `R`, and the
    /// default view). Falls back to a world fit when the population is empty.
    pub fn fit_bibites(&mut self) {
        self.camera = bibite_view_camera(&self.world, self.camera.screen);
        self.view_mode = ViewMode::Bibites;
    }

    /// Sets the camera to an exact Unity orthographic size (--ortho-size).
    ///
    /// Unity's Camera.orthographicSize is half the visible world height, so
    /// zoom = viewport_height / (2 * ortho_size) maps world units to pixels
    /// exactly like the game camera at that size (used for reference-frame
    /// comparison screenshots).
    pub fn set_ortho_size(&mut self, ortho_size: f32, viewport_height: f32) {
        self.zoom_target = None;
        if !(ortho_size.is_finite() && ortho_size > 0.0) {
            return;
        }
        let screen_height = viewport_height.max(1.0);
        self.camera.zoom =
            (screen_height / (2.0 * ortho_size)).clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM);
        self.view_mode = ViewMode::Manual;
    }

    /// Overrides the camera centre and/or zoom (CLI `--center`/`--zoom`).
    ///
    /// Both are optional so a demo can set only the zoom (keeping the default
    /// bibite centre) or only the centre. Either option switches the camera to
    /// [`ViewMode::Manual`] so window resizes do not throw the framing away.
    pub fn set_view(&mut self, center: Option<Vec2>, zoom: Option<f32>) {
        if let Some(center) = center {
            self.camera.center = center;
        }
        if let Some(zoom) = zoom {
            self.camera.zoom = zoom.clamp(Camera::MIN_ZOOM, Camera::MAX_ZOOM);
        }
        if center.is_some() || zoom.is_some() {
            self.view_mode = ViewMode::Manual;
        }
    }

    /// Handles one frame of input. Never advances the simulation (see
    /// [`App::advance`]), so it is deterministic and testable.
    pub fn handle_input(&mut self, input: &FrameInput) {
        // The world must be home (the window joins the helper's ticks right after the frame is presented).
        self.join_overlapped_ticks();
        self.cursor = input.cursor;
        self.pointer_down = input.primary_down;
        self.lineage_input(input);
        self.graphs_legend_open = self.panels.is_open(crate::ui::PanelKind::Graphs)
            && !self.graphs_genes
            && crate::hud::graphs_legend_hovered(
                self,
                input.cursor,
                self.graphs_legend_open,
                self.camera.screen.x,
                self.camera.screen.y,
            );
        self.sync_escape_stack();
        self.sync_save_panel();
        if input.quit {
            self.escape_pressed();
        }
        if self.dyn_panel.drag.is_none()
            && self.dyn_panel.material_drag.is_none()
            && self.dyn_panel.zone_drag.is_none()
        {
            self.flush_undo_drag();
        }
        if (input.undo || input.redo) && self.value_edit.is_none() {
            self.undo_or_redo(input.redo);
        }
        // Space is a keyboard control: ignored while the pause menu / a dialog is
        // open or a hotkey is being rebound (`EscapePanel` blocks the keyboard).
        if input.toggle_pause
            && self.hotkey_listening.is_none()
            && self.confirm_dialog.is_none()
            && self.value_edit.is_none()
            && self.tag_edit.is_none()
            && self.zone_name_edit.is_none()
            && self.spawn_tag_edit.is_none()
            && self.bibite_editor.is_none()
            && self.expanded_brain.is_none()
            && self.scenario_saver.is_none()
            // `UserControl.SetKeyboardBlockFromSource("Challenge", true)` when the challenge ends.
            && !self.challenge_end_shown
            && !self.panels.is_open(crate::ui::PanelKind::Escape)
            // `SaveGamePanel.OpenPanel`: `AllowControl = false`.
            && !self.panels.is_open(crate::ui::PanelKind::SaveGame)
        {
            self.paused = !self.paused;
            self.accumulator = 0.0;
        }
        // `UserControl.Update` / `CameraManager.Update` hotkeys. They are ignored while
        // a key is being rebound or a dialog / the pause menu is open, and Insert,
        // Delete and F5 are disabled during challenges (`UserControl.cs:114-180`).
        let hotkeys_live = self.hotkey_listening.is_none()
            && self.confirm_dialog.is_none()
            && self.dropdown_open.is_none()
            && self.save_dialog.is_none()
            && self.scenario_saver.is_none()
            && self.tag_edit.is_none()
            && self.zone_name_edit.is_none()
            && self.spawn_tag_edit.is_none()
            && self.value_edit.is_none()
            && !self.species_ui.typing()
            && self.bibite_editor.is_none()
            && self.expanded_brain.is_none()
            && !self.challenge_end_shown
            && !self.panels.is_open(crate::ui::PanelKind::Escape)
            && !self.panels.is_open(crate::ui::PanelKind::SaveGame);
        // `UserControl.Update` returns early without `AllowSelection` (the placer turns it off):
        // the random selections, Insert, Delete and F5 stop with it; the camera keys do not.
        let selection_live =
            hotkeys_live && self.placer.is_none() && self.tool != crate::ui::ToolKind::Pellet;
        let edit_keys_live = selection_live && self.challenge.is_none();
        let raw_input = *input;
        let input = &FrameInput {
            select_random_bibite: input.select_random_bibite && selection_live,
            select_high_generation: input.select_high_generation && selection_live,
            select_oldest: input.select_oldest && selection_live,
            select_random_egg: input.select_random_egg && selection_live,
            select_random_zone: input.select_random_zone && selection_live,
            select_autopanner: input.select_autopanner && selection_live,
            camera_home: input.camera_home && hotkeys_live,
            zoom_key: if hotkeys_live { input.zoom_key } else { 0.0 },
            move_axis: if hotkeys_live {
                input.move_axis
            } else {
                Vec2::ZERO
            },
            speed_scale_step: if hotkeys_live {
                input.speed_scale_step
            } else {
                0
            },
            digit: if hotkeys_live { input.digit } else { None },
            toggle_pause: input.toggle_pause && hotkeys_live,
            toggle_hud: input.toggle_hud && hotkeys_live,
            copy_tag: input.copy_tag && hotkeys_live,
            paste_tag: input.paste_tag && hotkeys_live,
            step: input.step && hotkeys_live,
            quick_save: input.quick_save && edit_keys_live,
            lay_egg: input.lay_egg && edit_keys_live,
            kill_target: input.kill_target && edit_keys_live,
            ..*input
        };
        // `UserControl.Update`: with Ctrl held the pick repeats whenever the target is gone.
        // The dialog's fields take the typed characters first (the tag field drops them when it is
        // not being edited).
        self.edit_save_dialog(&raw_input);
        self.edit_scenario_saver(&raw_input);
        self.edit_save_name(&raw_input);
        self.edit_editor_text(&raw_input);
        // The Expanded Brain View's force simulation runs with the real frame time.
        self.expanded_brain_frame(raw_input.dt);
        self.edit_zone_name(&raw_input);
        self.edit_spawn_tag(&raw_input);
        self.edit_value(&raw_input);
        self.species_edit_typing(&raw_input);
        self.edit_species_tag(&raw_input);
        if self.tag_edit.is_none()
            && self.zone_name_edit.is_none()
            && self.spawn_tag_edit.is_none()
            && !self.species_ui.typing()
            && self.bibite_editor.as_ref().is_none_or(|session| {
                session.view.focus.is_none()
                    && !session.view.brain.label_focus
                    && !session.view.brain.filter_focus
            })
        {
            self.edit_caret_owner = 0;
        }
        crate::text_field::set_display_caret(if self.edit_caret_owner == 0 {
            crate::text_field::Caret {
                pos: usize::MAX,
                anchor: None,
            }
        } else {
            self.edit_caret
        });
        if input.copy_tag && self.target_is_bibite_or_egg() {
            // `GUIManager.CopyTagOfTarget`.
            self.clipboard_out = Some(self.target_tag().unwrap_or_default());
        }
        if input.paste_tag {
            self.paste_tag();
        }
        if input.select_random_bibite {
            if input.ctrl_down {
                self.reselect = Some(Reselect::Random);
            }
            self.select_random_bibite();
        }
        if input.select_high_generation {
            if input.ctrl_down {
                self.reselect = Some(Reselect::HighestGeneration);
            }
            self.select_highest_generation();
        }
        if input.select_oldest {
            if input.ctrl_down {
                self.reselect = Some(Reselect::Oldest);
            }
            self.select_oldest();
        }
        if input.select_random_egg {
            self.select_random_egg();
        }
        if input.select_random_zone {
            self.select_random_zone();
        }
        if input.select_autopanner {
            self.select_autopanner();
        }
        if input.quick_save {
            self.save_world(true);
        }
        // `BrainPanelCommon.UpdatePanel`: the sort keys of the open Brain tab.
        if self.panels.is_open(crate::ui::PanelKind::Lineage)
            && self.species_info.is_some()
            && self.lineage_tab == 2
            && !self.species_ui.typing()
        {
            for (key, times) in input.brain_sort_keys.iter().zip([1, 6, 8]) {
                if *key {
                    self.brain_sort_n(times);
                }
            }
            if input.brain_hidden_down {
                self.brain_sort_hidden(input.dt, if input.right_ctrl_down { 0.0 } else { 1.0 });
            }
        }
        // The same keys sort the inspector's Brain tab while it is open (each `BrainPanelCommon.UpdatePanel` reads them).
        if self.inspector_visible()
            && self.inspector_tab == InspectorTab::Brain
            && self.tag_edit.is_none()
        {
            for (key, times) in input.brain_sort_keys.iter().zip([1, 6, 8]) {
                if *key {
                    self.inspector_brain_sort_n(times);
                }
            }
            if input.brain_hidden_down {
                self.inspector_brain_sort_hidden(
                    input.dt,
                    if input.right_ctrl_down { 0.0 } else { 1.0 },
                );
            }
        }
        if input.lay_egg {
            self.invoke_command(crate::ui::ControlCommand::LayEggs);
        }
        if input.kill_target {
            if self.multi.is_some() {
                // `UserControl.Update`: Delete acts on the multi-selection when there is one.
                self.kill_multi_selection();
            } else {
                self.kill_selected();
            }
        }
        if input.camera_home {
            self.clear_target();
            self.camera.center = Vec2::ZERO;
            self.gradual_input = Vec2::ZERO;
            self.view_mode = ViewMode::Manual;
        }
        // `CameraManager.Update`/`LateUpdate`: PageUp/PageDown rescale the camera
        // speed; arrows/WASD move it with a smoothed input; Ctrl+right-drag
        // slides towards the cursor; middle-drag zooms.
        if input.speed_scale_step > 0 {
            self.camera_speed_scale *= 1.25;
        } else if input.speed_scale_step < 0 {
            self.camera_speed_scale /= 1.25;
        }
        let ortho = crate::render::zoom_to_ortho(self.camera.zoom, self.camera.screen.y.max(1.0));
        let cam_speed = ortho * self.camera_speed_scale;
        let dt = input.dt.clamp(0.0, 0.25);
        // `CameraManager.LateUpdate`: `ArrowsMove` only runs with the setting on.
        let move_axis = if self.allow_arrow_keys {
            input.move_axis
        } else {
            Vec2::ZERO
        };
        if move_axis == Vec2::ZERO {
            self.gradual_input = Vec2::ZERO;
        } else {
            self.gradual_input += 2.0 * (move_axis - self.gradual_input) * dt;
            self.camera.center += self.gradual_input * cam_speed * dt;
            self.view_mode = ViewMode::Manual;
            self.follow_selected = false;
        }
        // `EffectTower.Update`: the right button cancels a tower that is still being placed.
        if input.secondary_down
            && matches!(
                self.tool,
                crate::ui::ToolKind::Tower
                    | crate::ui::ToolKind::PheroTower
                    | crate::ui::ToolKind::Killer
            )
        {
            self.tool = crate::ui::ToolKind::Inspect;
        }
        // `CameraManager.MouseDrag` / `MouseSlide`: holding the right button deselects the target.
        if input.secondary_down && self.has_target() {
            self.clear_target();
        }
        if input.secondary_down && input.ctrl_down {
            self.pan_last = None;
            self.follow_selected = false;
            let screen = self.camera.screen;
            let offset = 2.0 * (input.cursor - screen * 0.5) / screen.y.max(1.0);
            let slide = offset * offset.length() * cam_speed * dt;
            // Screen y grows downwards, world y upwards.
            self.camera.center += Vec2::new(slide.x, -slide.y);
            self.view_mode = ViewMode::Manual;
        }
        if input.middle_down {
            if input.middle_pressed {
                self.scroll_drag_start_y = input.cursor.y;
            }
            // `MouseDragScroll`: screen y grows downwards while Unity's grows up.
            let amount = (self.scroll_drag_start_y - input.cursor.y)
                / self.camera.screen.y.max(1.0)
                * self.camera_speed_scale
                * dt;
            if amount != 0.0 {
                let height = self.camera.screen.y.max(1.0);
                let target = crate::render::clamp_ortho_size(
                    ortho * (1.0 - amount),
                    self.world.settings.independents.simulation_size,
                );
                self.camera.zoom = crate::render::ortho_to_zoom(target, height);
                self.zoom_target = None;
                self.view_mode = ViewMode::Manual;
            }
        }
        // Right-drag pans the camera and drops the follow target.
        if input.secondary_down && !input.ctrl_down {
            if let Some(last) = self.pan_last {
                let delta = input.cursor - last;
                if delta.length_sq() > 0.0 {
                    self.camera.pan_screen(delta);
                    self.view_mode = ViewMode::Manual;
                    self.follow_selected = false;
                }
            }
            self.pan_last = Some(input.cursor);
        } else {
            self.pan_last = None;
        }
        if input.zoom_key != 0.0 {
            // `CameraManager.CameraZoom(ratio)`: camSize -= camSize * ratio.
            let height = self.camera.screen.y.max(1.0);
            let ortho = crate::render::zoom_to_ortho(self.camera.zoom, height);
            let target = crate::render::clamp_ortho_size(
                ortho * (1.0 - input.zoom_key),
                self.world.settings.independents.simulation_size,
            );
            self.camera.zoom = crate::render::ortho_to_zoom(target, height);
            self.zoom_target = None;
            self.view_mode = ViewMode::Manual;
        }
        if let Some(key) = input.digit
            && self.target_is_bibite_or_egg()
        {
            // `GUIManager.Update` (cs:180-195): with a bibite or egg selected the digits 1-4 open
            // the Stats / Genes / Biology / Brain panels (an egg has no Biology panel: its 3 is
            // the Brain and 4 does nothing). Without a target the digits do nothing.
            let egg = self.selected.is_none();
            let tab = match (key, egg) {
                (1, _) => Some(InspectorTab::Stats),
                (2, _) => Some(InspectorTab::Genes),
                (3, false) => Some(InspectorTab::Biology),
                (3, true) | (4, false) => Some(InspectorTab::Brain),
                _ => None,
            };
            if let Some(tab) = tab {
                self.open_bibite_panel(tab, true);
            }
        }
        if input.step {
            self.paused = true;
            self.world.tick();
            self.step_tails();
            self.sim_ticks += 1;
            self.accumulator = 0.0;
            self.refresh_overlay(0.0);
        }
        if input.fit {
            self.fit_world();
        }
        if input.fit_bibites || input.reset_view {
            self.fit_bibites();
        }
        if input.toggle_grid {
            self.scene_options.grid = !self.scene_options.grid;
        }
        if input.toggle_zones {
            self.scene_options.zones = !self.scene_options.zones;
        }
        if input.toggle_pellets {
            self.scene_options.pellets = !self.scene_options.pellets;
        }
        if input.toggle_pheromones {
            self.scene_options.pheromones = !self.scene_options.pheromones;
        }
        if input.toggle_hud {
            self.show_hud = !self.show_hud;
        }
        // The mouse wheel scrolls the inspector's gene list when the cursor is
        // over the selection panel (the game ignores scroll over UI for zoom).
        let over_inspector = self.inspector_visible()
            && matches!(
                self.inspector_tab,
                InspectorTab::Genes | InspectorTab::Biology | InspectorTab::Brain
            )
            && inspector_wheel_zone(self.camera.screen, input.cursor);
        if input.wheel.abs() > 0.0 && over_inspector {
            let rows = match (self.inspector_tab, self.selection.as_ref()) {
                (InspectorTab::Biology, Some(panel)) => panel.biology.len(),
                (InspectorTab::Brain, Some(panel)) => panel.brain_rows.len(),
                _ => 35,
            };
            let max_start = rows.saturating_sub(12);
            if input.wheel > 0.0 {
                self.genes_scroll = self.genes_scroll.saturating_sub(2);
            } else {
                self.genes_scroll = (self.genes_scroll + 2).min(max_start);
            }
        } else if input.wheel.abs() > 0.0 {
            // Game `CameraManager.CameraZoom`: camSize -= camSize*ratio with
            // ratio = delta/10 * scrollSpeed, clamped to [5, max(250, 2*size)]. It sets the
            // orthographic size at once, so the zoom is about the screen centre (the camera
            // does not move) and there is no easing.
            // Live value + formula: assets/game/reference/camera/live_camera_controls.json
            // (CameraManager.scrollSpeed = 1.0, speedScale = 1.0, camSize = 400).
            const SCROLL_SPEED: f32 = 1.0;
            let height = self.camera.screen.y.max(1.0);
            let current_ortho = crate::render::zoom_to_ortho(self.camera.zoom, height);
            let ratio = crate::render::wheel_zoom_ratio(input.wheel, SCROLL_SPEED);
            let target_ortho = crate::render::clamp_ortho_size(
                current_ortho * (1.0 - ratio),
                self.world.settings.independents.simulation_size,
            );
            self.camera.zoom = crate::render::ortho_to_zoom(target_ortho, height);
            self.zoom_target = None;
            self.view_mode = ViewMode::Manual;
        }
        if self.placer.is_some() {
            // `BibitePlacer.UpdatePanel`: every left press off the UI places a bibite; clicks
            // select nothing meanwhile (`AllowSelection` is off).
            if input.primary_pressed {
                // A press on the world takes the focus off the custom tag field first.
                if self.tag_edit.is_some() {
                    self.commit_species_tag();
                }
                let world = self.camera.screen_to_world(input.cursor);
                self.place_bibite(world);
            }
        } else if input.primary_pressed && self.tool != crate::ui::ToolKind::Inspect {
            let world = self.camera.screen_to_world(input.cursor);
            self.apply_tool(world);
        } else if input.primary_down && self.tool == crate::ui::ToolKind::Pellet {
            // `PelletPlacer.UpdatePanel`: holding the button keeps placing a
            // pile every 1.5 pile radii of cursor travel.
            let world = self.camera.screen_to_world(input.cursor);
            let pile = self.world.pellet_placer_pile_radius(
                self.tool_settings.material,
                self.tool_settings.pellet_count,
                self.tool_settings.pellet_energy,
            );
            if self
                .pellet_last_placement
                .is_none_or(|last| last.distance(world) > 1.5 * pile)
            {
                self.apply_tool(world);
            }
        } else {
            // A press on the world takes the focus off the tag field, which confirms it
            // (`TMP_InputField.onEndEdit`), before the click can change the target; a zone's
            // name field just closes (`onDeselect`).
            if input.primary_pressed && self.tag_edit.is_some() {
                self.commit_species_tag();
            }
            if input.primary_pressed {
                self.zone_name_edit = None;
                self.value_edit = None;
            }
            self.handle_drag(input);
        }
    }

    /// The left button on the world (`UserControl.EnableMultiSelect`): a press shorter than
    /// [`crate::selection::CLICK_MAX_SECONDS`] is a click, a longer one draws a selection
    /// rectangle (the left button never pans: the camera pans with the right button).
    pub(super) fn handle_drag(&mut self, input: &FrameInput) {
        if input.primary_pressed {
            let world = self.camera.screen_to_world(input.cursor);
            let on_entity = crate::selection::entity_at(&self.world, world);
            let on_pellet = if on_entity.is_none() {
                crate::selection::pellet_at(&self.world, world)
            } else {
                None
            };
            // The towers are drawn below the bibites, eggs and pellets: they take the press only
            // where none of those is.
            let on_tool = if on_entity.is_none() && on_pellet.is_none() {
                crate::selection::tool_at(&self.world, world)
            } else {
                None
            };
            let grab = match on_entity {
                Some(crate::selection::Entity::Bibite(id)) => Some(Grab::Bibite(id)),
                Some(crate::selection::Entity::Egg(id)) => Some(Grab::Egg(id)),
                None => on_pellet
                    .map(Grab::Pellet)
                    .or_else(|| on_tool.map(Grab::Tool)),
            };
            self.drag = Some(DragState {
                start: input.cursor,
                cursor: input.cursor,
                held: 0.0,
                on_entity,
                on_tool,
                grab,
            });
        }
        if !input.primary_down && !input.primary_released {
            // The release was missed (focus lost mid-drag): drop the gesture.
            self.drag = None;
        }
        if input.primary_down
            && let Some(drag) = &mut self.drag
        {
            drag.cursor = input.cursor;
            drag.held += input.dt.max(0.0);
        }
        if input.primary_down
            && let Some(drag) = self.drag
            && let Some(grab) = drag.grab
        {
            self.drag_body(grab, drag.held, input);
        }
        if input.primary_released
            && let Some(drag) = self.drag.take()
        {
            if drag.held < crate::selection::CLICK_MAX_SECONDS {
                self.click_select(drag.on_entity, drag.on_tool, input.cursor);
            } else if drag.on_entity.is_none() && drag.on_tool.is_none() {
                self.rectangle_select(drag.start, input.cursor);
            }
        }
    }

    /// `DraggableObject.OnMouseDrag`: a body held by the button follows the cursor. Bibites and eggs
    /// (targetable) only after the click time and never while selected; pellets at once. Ctrl turns
    /// the body towards the cursor instead. Nothing moves in a challenge or while the pause menu
    /// has the controls.
    pub(super) fn drag_body(&mut self, grab: Grab, held: f32, input: &FrameInput) {
        if self.challenge_is_running() || self.panels.is_open(crate::ui::PanelKind::Escape) {
            return;
        }
        let targetable = !matches!(grab, Grab::Pellet(_));
        if targetable && held < crate::selection::CLICK_MAX_SECONDS {
            return;
        }
        let mouse = self.camera.screen_to_world(input.cursor);
        let paused = self.paused;
        let speed = self.engine_speed().max(MIN_SPEED);
        let (pos, rot) = match grab {
            Grab::Bibite(id) => match self.world.bibites.motion(id) {
                Some(motion) => (motion.pos, Some(motion.rot)),
                None => return,
            },
            Grab::Egg(id) => match self.world.eggs.get(id) {
                Some(egg) => (egg.pos, Some(egg.rot)),
                None => return,
            },
            Grab::Pellet(id) => match self.world.pellets.pos(id) {
                Some(pos) => (pos, None),
                None => return,
            },
            // A tower or colour killer has no rigid body: it jumps to the cursor. The selected one
            // stays put and one that follows a zone is put back every tick (`set_tool_position`).
            Grab::Tool(save_id) => {
                if self.selected_tool == Some(save_id) {
                    return;
                }
                if let Some(id) = self.tool_id_of(save_id)
                    && self.world.set_tool_position(id, mouse)
                {
                    self.refresh_overlay(1.0);
                }
                return;
            }
        };
        let offset = mouse - pos;
        if input.ctrl_down {
            // Turn: `up += (1 - |mouse from centre|) * speed / 2 * dir * dt`; paused, snap to the cursor.
            let Some(rot) = rot else {
                return;
            };
            let up = Vec2::Y.rotate(rot);
            let direction = offset.normalize_or(Vec2::ZERO);
            let new_up = if paused {
                direction
            } else {
                let screen = self.camera.screen;
                let from_centre =
                    (input.cursor - screen * 0.5) / screen.x.max(screen.y).max(1.0) * 2.0;
                let steer = (1.0 - from_centre.length()) * DRAG_SPEED / 2.0;
                (up + direction * steer * input.dt.max(0.0)).normalize_or(Vec2::ZERO)
            };
            if new_up != Vec2::ZERO {
                let new_rot = (-new_up.x).atan2(new_up.y);
                match grab {
                    Grab::Bibite(id) => {
                        if let Some(motion) = self.world.bibites.motion_mut(id) {
                            motion.rot = new_rot;
                        }
                    }
                    Grab::Egg(id) => {
                        if let Some(egg) = self.world.eggs.get_mut(id) {
                            egg.rot = new_rot;
                        }
                    }
                    Grab::Pellet(_) | Grab::Tool(_) => {}
                }
            }
            return;
        }
        // The selected body is not dragged (`controller.CompareTarget`).
        let is_target = match grab {
            Grab::Bibite(id) => self.selected == Some(id),
            Grab::Egg(id) => self.selected_egg == Some(id),
            Grab::Pellet(_) | Grab::Tool(_) => false,
        };
        if is_target {
            return;
        }
        // Running: velocity `speed * offset / timeScale`; paused: jump to the cursor.
        let velocity = if paused {
            Vec2::ZERO
        } else {
            offset * (DRAG_SPEED / speed)
        };
        match grab {
            Grab::Bibite(id) => {
                if let Some(motion) = self.world.bibites.motion_mut(id) {
                    motion.vel = velocity;
                    if paused {
                        motion.pos = mouse;
                    }
                }
            }
            Grab::Egg(id) => {
                if let Some(egg) = self.world.eggs.get_mut(id) {
                    egg.vel = velocity;
                    if paused {
                        egg.pos = mouse;
                    }
                }
            }
            Grab::Pellet(id) => {
                if paused {
                    self.world.move_pellet(id, mouse);
                } else {
                    self.world.pellets.set_velocity(id, velocity);
                }
            }
            Grab::Tool(_) => {}
        }
    }

    /// Drops the multi-selection and the single target (`UserControl.SelectTarget(null)`), which
    /// also cancels a pending Ctrl-repeat.
    pub(super) fn clear_target(&mut self) {
        self.reselect = None;
        self.reselect_tag = None;
        self.reselect_timer = None;
        self.corpse_listener = false;
        self.multi = None;
        self.selected = None;
        self.selected_egg = None;
        self.selection = None;
        self.follow_selected = false;
        self.selected_tool = None;
        self.selected_zone = None;
        self.selected_autopan = false;
        self.tool_panel_open = false;
        self.tool_drag = None;
    }

    /// Whether the tag field being typed into is the placer's custom tag.
    #[must_use]
    pub fn tag_edit_is_placer(&self) -> bool {
        self.tag_edit_is_placer
    }

    /// `BibitePlacer.ButtonFromTemplatePressed`: the custom tag resets, the template selector
    /// opens and the game pauses while it is open.
    pub(super) fn begin_bibite_placer(&mut self) {
        self.placer_options.tag.clear();
        self.template_pick = Some(TemplateUse::PlaceBibite);
        if self.placer_pause.is_none() {
            self.placer_pause = Some(self.paused);
            self.paused = true;
            self.accumulator = 0.0;
        }
        self.panels.open(crate::ui::PanelKind::Library);
    }

    /// The template selector closed without a choice (`onCancelAction`), or was left for any other
    /// reason: the pick ends and the game goes back to its previous pause.
    pub fn cancel_template_pick(&mut self) {
        self.template_pick = None;
        self.restore_placer_pause();
    }

    /// `BibitePlacer.RemoveSelectorListeners`: `TogglePauseGame("bibitePlacer", isUnpause: true)`.
    pub(super) fn restore_placer_pause(&mut self) {
        if let Some(previous) = self.placer_pause.take() {
            self.paused = previous;
            self.accumulator = 0.0;
        }
    }

    /// `BibitePlacer.PlaceBibitesFromTemplate`: the picked template becomes the one placed. The
    /// selector's pause ends, the target is dropped, selection is disabled (`AllowSelection`) and
    /// the options panel opens.
    pub fn start_bibite_placer(&mut self, path: &Path) {
        self.template_pick = None;
        self.restore_placer_pause();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        match bibites_io::load_template(path) {
            Ok(loaded) => {
                let template = TemplateSource::new(
                    file_name.to_owned(),
                    loaded.genome,
                    loaded.meta,
                    loaded.brain,
                );
                self.clear_target();
                self.placer = Some(BibitePlacer { template });
                self.last_action = format!("placing {file_name}");
            }
            Err(error) => self.last_action = format!("could not read {file_name}: {error}"),
        }
    }

    /// `BibitePlacer.ClosePanel`: placement mode ends and selection works again.
    pub(super) fn close_placer(&mut self) {
        self.placer = None;
        if self.tag_edit_is_placer {
            self.tag_edit = None;
            self.tag_edit_is_placer = false;
        }
    }

    /// `BibitePlacer.UpdatePanel`: a left press on the world spawns the template there with the
    /// panel's choices (`WorldObjectsSpawner.SpawnBibiteFromTemplate`); an egg takes the randomize-genes
    /// choice as well (`SpawnEggFromTemplate`).
    pub(super) fn place_bibite(&mut self, pos: Vec2) {
        let Some(placer) = &self.placer else {
            return;
        };
        let options = &self.placer_options;
        let tag = options.tag.clone();
        let result = if options.growth_at_spawn == GrowthAtSpawn::Egg {
            self.world
                .spawn_template_at_randomized(
                    &placer.template,
                    pos,
                    None,
                    GrowthAtSpawn::Egg,
                    options.tagging,
                    &tag,
                    options.randomize_genes,
                )
                .map(|_| ())
        } else {
            self.world
                .spawn_bibite_from_template(
                    &placer.template,
                    options.growth_at_spawn,
                    options.tagging,
                    &tag,
                    pos,
                    options.randomize_genes,
                )
                .map(|_| ())
        };
        match result {
            Ok(()) => {
                self.last_action = format!("placed {}", placer.template.name);
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("placing failed: {error}"),
        }
    }

    /// The tower or colour killer with this save id, in the tool table.
    pub(super) fn tool_id_of(&self, save_id: u64) -> Option<bibites_core::ids::ToolId> {
        self.world
            .tools
            .tools()
            .iter()
            .position(|tool| tool.save_id() == save_id)
            .and_then(bibites_core::tools::ToolStore::tool_id_at)
    }

    /// The selected tower or colour killer, in the tool table.
    #[must_use]
    pub fn selected_tool_id(&self) -> Option<bibites_core::ids::ToolId> {
        self.selected_tool
            .and_then(|save_id| self.tool_id_of(save_id))
    }

    /// `UserControl.target != null`: a bibite, an egg, a tower or a colour killer is selected.
    pub(super) fn has_target(&self) -> bool {
        self.target_is_bibite_or_egg()
            || self.selected_tool.is_some()
            || self.selected_zone.is_some()
            || self.selected_autopan
    }

    /// `UserControl.SelectTarget(tower)` and `GUIManager.OnTargetChanged`: the previous target and
    /// the multi-selection go, the bibite panels close and the tower's panel opens. Selecting the
    /// tower that is already the target does nothing.
    pub(super) fn select_tool(&mut self, save_id: u64) {
        if self.selected_tool == Some(save_id) || self.tool_id_of(save_id).is_none() {
            return;
        }
        self.clear_target();
        self.selected_tool = Some(save_id);
        self.tool_panel_open = true;
        // The camera follows the target, whatever it is (`CameraManager.SetFollowTarget`).
        self.follow_selected = true;
    }

    /// `EffectTower.Place`: a placed tower selects itself.
    pub(super) fn select_placed_tool(&mut self, id: bibites_core::ids::ToolId) {
        if let Some(save_id) = self
            .world
            .tools
            .get(id)
            .map(bibites_core::tools::Tool::save_id)
        {
            self.select_tool(save_id);
        }
    }

    /// The tower panel's Remove button and the Delete key on a colour killer
    /// (`PheroTowerPanel.DestroyTarget`, `GUIManager.TryKillTarget`): the tool is destroyed and
    /// the target cleared.
    pub(super) fn remove_selected_tool(&mut self) {
        let Some(id) = self.selected_tool_id() else {
            return;
        };
        if self.world.remove_tool(id) {
            self.last_action = "removed tower".to_owned();
        }
        self.clear_target();
        self.refresh_overlay(1.0);
    }

    /// A tower panel slider follows the cursor (`SettingSlider.SetValueFromSlider`).
    pub fn tool_slide(&mut self, field: u8, track: (f32, f32), cursor_x: f32) {
        let Some(id) = self.selected_tool_id() else {
            return;
        };
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        crate::tower_panel::slide(&mut self.world, id, field, (x - track.0) / span);
    }

    /// What the scene draws for the towers: the placement ghost following the cursor and the
    /// selected tool.
    pub(super) fn tool_view(&self) -> crate::render::ToolView {
        use crate::render::GhostKind;
        let ghost = match self.tool {
            crate::ui::ToolKind::Tower => Some(GhostKind::Rad),
            crate::ui::ToolKind::PheroTower => Some(GhostKind::Phero),
            crate::ui::ToolKind::Killer => Some(GhostKind::Killer),
            _ => None,
        };
        crate::render::ToolView {
            ghost: ghost.map(|kind| (kind, self.camera.screen_to_world(self.cursor))),
            selected: self.selected_tool,
        }
    }

    /// A short click (`SelectClosestBibiteAroundCursor` or the pressed body's own click handler).
    /// Clearing the multi-selection happens on every click; clicking empty space leaves the
    /// current target selected.
    pub(super) fn click_select(
        &mut self,
        hit: Option<crate::selection::Entity>,
        tool: Option<u64>,
        cursor: Vec2,
    ) {
        self.multi = None;
        match hit {
            Some(crate::selection::Entity::Bibite(id)) => {
                self.select_bibite(id);
                return;
            }
            Some(crate::selection::Entity::Egg(id)) => {
                self.select_egg(id);
                return;
            }
            None => {}
        }
        // `TargetObjectOnClick` selects the tower first; `SelectClosestBibiteAroundCursor`, which
        // runs after it in the same frame, then replaces it when a bibite is within reach.
        if let Some(save_id) = tool {
            self.select_tool(save_id);
        }
        let height = self.camera.screen.y.max(1.0);
        let radius = crate::render::zoom_to_ortho(self.camera.zoom, height) * self.selection_radius;
        let center = self.camera.screen_to_world(cursor);
        let camera = &self.camera;
        let screen = camera.screen;
        let on_screen = |point: Vec2| {
            let at = camera.world_to_screen(point);
            at.x >= 0.0 && at.x <= screen.x && at.y >= 0.0 && at.y <= screen.y
        };
        if let Some(id) =
            crate::selection::closest_bibite_in_circle(&self.world, center, radius, on_screen)
        {
            self.select_bibite(id);
        }
    }

    /// A released drag (`UserControl.SelectObjectsInRectangle`).
    pub(super) fn rectangle_select(&mut self, start: Vec2, end: Vec2) {
        let camera = &self.camera;
        let picked = crate::selection::select_in_rectangle(
            &self.world,
            |point| camera.world_to_screen(point),
            camera.screen,
            start,
            end,
        );
        let has_target = self.selected.is_some() || self.selected_egg.is_some();
        if picked.is_empty() {
            // Nothing inside: the panel closes and the current target is dropped.
            self.clear_target();
        } else if picked.len() == 1 && picked.bibites.len() == 1 {
            // A lone bibite becomes the ordinary selection (no panel).
            let id = picked.bibites[0];
            self.multi = None;
            self.select_bibite(id);
        } else if picked.len() == 1 {
            // A lone egg or pellet opens the panel; the target stays.
            self.multi = Some(picked);
        } else {
            // The game opens the panel, then deselects the target, and that deselection closes
            // the panel again: with something selected a drag only clears the target.
            self.multi = Some(picked);
            if has_target {
                self.clear_target();
            }
        }
    }

    /// `SelectionPanel.KillSelection` (Delete key and the panel's button); closes the panel.
    pub(super) fn kill_multi_selection(&mut self) {
        let Some(multi) = self.multi.take() else {
            return;
        };
        let affected = multi.kill(&mut self.world);
        self.last_action = format!("deleted {affected} entities");
        self.refresh_overlay(1.0);
    }

    /// Applies actions emitted by the themed HUD (UI-first input routing).
    pub fn apply_ui_actions(&mut self, actions: &[UiAction]) {
        for action in actions {
            // Pressing anything but one of the Brain tab's own text fields takes the keyboard off them (the event system deselects
            // the field on any other press; its text stays, as `OnDeselect` is not Escape).
            if !matches!(
                action,
                UiAction::Editor(crate::template_editor_ui::EditorAction::Brain(
                    crate::brain_editor_ui::BrainAction::FocusLabel
                        | crate::brain_editor_ui::BrainAction::FocusFilter
                ))
            ) && let Some(session) = self.bibite_editor.as_mut()
            {
                session.view.brain.label_focus = false;
                session.view.brain.filter_focus = false;
            }
            // Pressing any other control takes the focus off a species text field, which ends the
            // edit (`TMP_InputField.onEndEdit`) before the control acts.
            if self.species_ui.typing()
                && !matches!(
                    action,
                    UiAction::SpeciesNameEdit | UiAction::SpeciesNotes | UiAction::Consume
                )
            {
                self.species_commit_edit();
            }
            // Pressing anything but the edit field takes the focus off it (`onDeselect`): the field
            // closes without applying its text.
            if self.value_edit.is_some()
                && !matches!(
                    action,
                    UiAction::ValueEditInside | UiAction::DynEditValue(_)
                )
            {
                self.value_edit = None;
            }
            // The tag field keeps what was typed (it was written at each keystroke); a press
            // elsewhere only takes the focus off it.
            if !matches!(action, UiAction::BibiteTagEdit(_)) {
                self.spawn_tag_edit = None;
            }
            match *action {
                UiAction::TogglePause => {
                    self.paused = !self.paused;
                    self.accumulator = 0.0;
                }
                UiAction::Step => {
                    self.paused = true;
                    self.world.tick();
                    self.step_tails();
                    self.sim_ticks += 1;
                    self.accumulator = 0.0;
                    self.refresh_overlay(0.0);
                }
                UiAction::SetSpeed(speed) => self.set_target_speed(speed),
                UiAction::ToggleOverlay(kind) => match kind {
                    OverlayKind::Grid => {
                        self.scene_options.grid = !self.scene_options.grid;
                        self.store_save_option("Show Grid", self.scene_options.grid);
                    }
                    OverlayKind::Ruler => {
                        self.show_ruler = !self.show_ruler;
                        self.store_save_option("Show Ruler", self.show_ruler);
                    }
                    OverlayKind::Zones => {
                        self.scene_options.zones = !self.scene_options.zones;
                        self.store_save_option("Show Fertility", self.scene_options.zones);
                    }
                    OverlayKind::Pellets => {
                        self.scene_options.pellets = !self.scene_options.pellets
                    }
                    OverlayKind::Pheromones => {
                        self.scene_options.pheromones = !self.scene_options.pheromones;
                        self.store_save_option("Show Pheromones", self.scene_options.pheromones);
                    }
                    OverlayKind::Hud => self.show_hud = !self.show_hud,
                    // `VisibilityPanel`: the three switches write their `UserSettings` value (`store_save_option`).
                    OverlayKind::StatusBars => {
                        self.show_status_bars = !self.show_status_bars;
                        self.store_save_option("Show Status Bars", self.show_status_bars);
                    }
                    OverlayKind::FieldOfView => {
                        self.scene_options.fov = !self.scene_options.fov;
                        self.store_save_option(
                            "Show Selected Bibite Field Of View",
                            self.scene_options.fov,
                        );
                    }
                    OverlayKind::Targets => {
                        self.show_targets = !self.show_targets;
                        self.store_save_option(
                            "Show Targets Priority of Selected Bibite",
                            self.show_targets,
                        );
                    }
                },
                UiAction::Consume => {}
                // The tab buttons: `GUIManager.OpenBibitePanel(panel)` (pressing the open one closes it).
                UiAction::SetTab(tab) => self.open_bibite_panel(tab, true),
                UiAction::CloseInspector => {
                    self.selected = None;
                    self.selected_egg = None;
                    self.selection = None;
                }
                UiAction::DismissPopup => self.lineage_gate_popup = false,
                // Title-menu commands are handled by the menu loop, not the world.
                UiAction::Menu(_) => {}
                UiAction::ToggleScenarioSetting(index) => {
                    self.toggle_scenario_setting(usize::from(index))
                }
                // Handled continuously while the button is held (`speed_slide`).
                UiAction::SpeedSlide(..) => {}
                UiAction::DynTab(tab) => {
                    self.dyn_panel.tab = tab.min(4);
                    self.dyn_panel.scroll = 0.0;
                }
                UiAction::DynToggle(index) => self.dyn_toggle(usize::from(index)),
                // Handled continuously while the button is held (`dyn_drag`).
                UiAction::DynSlide(..) => {}
                // The Position tab's slider follows the cursor while it is held (`position_slide`).
                UiAction::PositionSlide(..) | UiAction::PositionSlideHandle(..) => {}
                // A held neuron of the Brain tab follows the cursor (`brain_drag_to`).
                UiAction::BrainNode(_) | UiAction::InspectorBrainNode(_) => {}
                UiAction::BrainSort => self.brain_sort(),
                UiAction::InspectorBrainSort => self.inspector_brain_sort_n(1),
                UiAction::BrainSavePositions => self.brain_save_positions(),
                UiAction::BrainResetPositions => self.brain_reset_positions(),
                UiAction::BrainToggleDifferences => self.brain_toggle_differences(),
                UiAction::ToggleEnergySort => self.sort_energy_details = !self.sort_energy_details,
                UiAction::DynEditValue(field) => self.open_value_edit(field),
                UiAction::ValueEditInside => {}
                UiAction::DynReset(index) => self.dyn_reset(&[usize::from(index)]),
                UiAction::DynSub(group) => self.dyn_panel.toggle_sub(group),
                UiAction::DynResetGroup(group) => {
                    let keys = crate::dyn_panel::sub_group_keys(self.dyn_panel.tab, group);
                    let indices: Vec<usize> = keys
                        .iter()
                        .filter_map(|key| crate::dyn_panel::ui_of(key).map(|(index, _)| index))
                        .collect();
                    self.dyn_reset(&indices);
                }
                // Scenario-editor controls: only the title-menu editor handles them.
                // A tower panel slider drag is followed by the window loop (`tool_slide`).
                UiAction::ToolSlide(..) => {}
                UiAction::SaveDialogFocus(which) => {
                    if let Some(dialog) = self.save_dialog.as_mut() {
                        dialog.focus_field(if which == 0 {
                            crate::save_dialog::Field::Name
                        } else {
                            crate::save_dialog::Field::Description
                        });
                    }
                }
                UiAction::SaveDialogToggle(which) => self.toggle_save_dialog_option(which),
                UiAction::ScenarioSaver(code) => self.scenario_saver_action(code),
                // A dropdown control was clicked: its list opens under it (`TMP_Dropdown.Show`).
                UiAction::DropdownOpen(target) => {
                    let anchor = self.click_rect;
                    self.open_dropdown_list(target, anchor);
                }
                UiAction::DropdownPick(index) => self.pick_dropdown_list(usize::from(index)),
                UiAction::DropdownClose => {
                    self.dropdown_open = None;
                    self.dropdown = None;
                }
                // `BibitePlacer`'s dropdowns (`SettingDropdown`: the next choice).
                UiAction::PlacerCycle(field) => {
                    crate::bibite_editor::cycle(&mut self.placer_options, field, &[]);
                }
                UiAction::ToolZone => {
                    if let Some(id) = self.selected_tool_id() {
                        crate::tower_panel::cycle_zone(&mut self.world, id);
                        self.refresh_overlay(1.0);
                    }
                }
                UiAction::ToolSwitch(field) => {
                    if let Some(id) = self.selected_tool_id() {
                        crate::tower_panel::flip_switch(&mut self.world, id, field);
                    }
                }
                // The world's default bibites: a slider drag is followed by the window loop.
                UiAction::BibiteSlide(..) => {}
                UiAction::BibiteCycle(index, field) => {
                    let zones: Vec<_> = self
                        .world
                        .zones
                        .zones
                        .iter()
                        .map(|zone| zone.config.0.clone())
                        .collect();
                    if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(index)) {
                        crate::bibite_editor::cycle(row, field, &zones);
                    }
                }
                UiAction::BibiteReset(index, field) => {
                    if let Some(row) = self.world.bibite_spawns.get_mut(usize::from(index)) {
                        crate::bibite_editor::reset_value(row, field);
                    }
                }
                UiAction::BibiteTagEdit(index) => {
                    if self.spawn_tag_edit != Some(index)
                        && self
                            .world
                            .bibite_spawns
                            .get(usize::from(index))
                            .is_some_and(|row| row.tagging == Tagging::CustomTagging)
                    {
                        self.spawn_tag_edit = Some(index);
                        // A new field: its caret starts at the end of its text.
                        self.edit_caret_owner = 0;
                    }
                }
                // `DefaultBibitesPanel.ItemClicked`: one item is open at a time; a click selects its item, and the open one is never closed by a click
                // (`BibiteSettingsHandle.OnPointerClick` only reacts while the edit section is closed).
                UiAction::ZoneOpen(2, index) => {
                    self.dyn_panel.open_items.retain(|open| open.0 != 2);
                    self.dyn_panel.open_items.push((2, index));
                }
                // The world's zones (`ZoneSettingsHandle`): a slider drag is followed by the
                // window loop, the other controls change the live zone at once.
                UiAction::ZoneSlide(..) => {}
                UiAction::ZoneToggle(index, field) => {
                    if let crate::zone_editor::ZoneRef::Animator(changer) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if field == crate::zone_editor::ANIM_REPEAT {
                            self.animator_toggle_repeat(changer);
                        }
                    } else if let crate::zone_editor::ZoneRef::Group(group) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if field == crate::zone_editor::GROUP_SCALE {
                            self.edit_group(group, |group| {
                                group.scale_with_sim = !group.scale_with_sim
                            });
                        }
                    } else {
                        let size = self.world.settings.independents.simulation_size;
                        self.edit_zone(usize::from(index), |zone, _| {
                            crate::zone_editor::toggle(zone, field);
                            crate::zone_editor::cap_position(zone, size);
                        });
                    }
                }
                UiAction::ZoneCycle(index, field) => {
                    let size = self.world.settings.independents.simulation_size;
                    self.edit_zone(usize::from(index), |zone, zones| {
                        crate::zone_editor::cycle(zone, field, zones, usize::from(index));
                        crate::zone_editor::cap_position(zone, size);
                    });
                }
                UiAction::ZoneReset(index, field) => {
                    if matches!(
                        crate::zone_editor::zone_ref(index),
                        crate::zone_editor::ZoneRef::Animator(_)
                    ) {
                        // The Start Time slider's reset button.
                        if let Some((info, _)) = self.animator_slider(index, field) {
                            self.animator_set_value(index, field, info.default, true);
                        }
                    } else {
                        let size = self.world.settings.independents.simulation_size;
                        self.edit_zone(usize::from(index), |zone, _| {
                            crate::zone_editor::reset(zone, field, size);
                        });
                    }
                }
                // `TextLineHandle.OpenEditSection`: the name becomes a text field.
                UiAction::ZoneNameEdit(index) => {
                    if let crate::zone_editor::ZoneRef::Animator(changer) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if let Some(changer) = self.world.settings_changers.get(changer) {
                            self.zone_name_edit = Some((usize::from(index), changer.name.clone()));
                        }
                    } else if let crate::zone_editor::ZoneRef::Group(group) =
                        crate::zone_editor::zone_ref(index)
                    {
                        if let Some(group) = self.world.zone_groups.get(group) {
                            self.zone_name_edit = Some((usize::from(index), group.name.clone()));
                        }
                    } else if let Some(zone) = self.world.zones.zones.get(usize::from(index)) {
                        self.zone_name_edit =
                            Some((usize::from(index), zone.config.0.name.clone()));
                    }
                }
                // `ZoneSettingsHandle`: an item opens and closes on its own (the bar closes it, a
                // click on a closed item opens it); several can be open.
                // A zone group's card (`ZoneGroupHandle.ToggleBody`) opens and closes on its own bar as well.
                UiAction::ZoneOpen(list @ (0 | 1 | 3), index) => {
                    let item = (list, index);
                    if let Some(at) = self.dyn_panel.open_items.iter().position(|o| *o == item) {
                        self.dyn_panel.open_items.remove(at);
                    } else {
                        self.dyn_panel.open_items.push(item);
                    }
                }
                UiAction::ZoneOpen(..) => {}
                // `ReorderableItem`: the card swaps places with its neighbour in the list as it is shown (the data keeps its order).
                UiAction::ListMove(list, index, up) => {
                    let len = match list {
                        0 => self.world.zones.explicit_count(),
                        1 => self.world.zone_groups.len(),
                        _ => self.world.settings_changers.len(),
                    };
                    self.dyn_panel.move_card(list, len, usize::from(index), up);
                }
                // The curve's graph: the window loop follows the press (a drag).
                UiAction::AnimGraph(..) => {}
                // The Energy tab's material blocks (`MatterMaterialSettingsHandle`): a slider drag
                // is followed by the window loop, the other controls act at once.
                UiAction::MaterialSlide(..) => {}
                UiAction::MaterialToggle(kind) => {
                    self.edit_material(kind, |slot, _| slot.decay = !slot.decay);
                }
                UiAction::MaterialReset(kind, field) => {
                    self.edit_material(kind, |slot, material| {
                        crate::zone_editor::reset_material_field(slot, material, field);
                    });
                }
                UiAction::MaterialResetAll(kind) => {
                    self.edit_material(kind, |slot, material| {
                        *slot = *bibites_core::settings::MaterialSettings::game_defaults()
                            .get(material);
                    });
                }
                // `DynamicSettingsPanel.OpenScenarioSaver`.
                UiAction::DynSaveScenario => self.open_scenario_saver(),
                UiAction::ShowToolbar(which) => {
                    if let Some(panel) = self.toolbar.get_mut(usize::from(which)) {
                        panel.show();
                    }
                }
                // `scaleButtons[k].interactable = stream.DepthHasData(k)`: a scale the stream has
                // no data for cannot be picked.
                UiAction::SetGraphsScale(index) => {
                    if self.graphs_depth_has_data(index) {
                        self.graphs_scale = index;
                    }
                }
                // `GraphsPanel.OpenGeneAnalysis` / `OpenHistoricalGraph`.
                UiAction::GraphsPage(genes) => self.graphs_genes = genes,
                UiAction::Editor(action) => self.apply_editor_action(action),
                UiAction::ExpandedBrain(action) => self.apply_expanded_action(action),
                UiAction::SavePanel(action) => self.save_panel_action(action),
                // The Gene Analysis slider follows the cursor while it is held (`graphs_gene_slide`).
                UiAction::GenesTimeSlide(..) | UiAction::GenesTimeSlideHandle(..) => {}
                // Any positive target time scale forces play (`TimeController.SetTarget`).
                UiAction::SetSpeedSlider(speed) => {
                    self.set_target_speed(speed);
                    self.paused = false;
                    self.accumulator = 0.0;
                }
                // The lineage panel has the species-log gate and needs a data refresh.
                UiAction::OpenPanel(crate::ui::PanelKind::Lineage) => {
                    self.invoke_command(crate::ui::ControlCommand::OpenLineage);
                }
                UiAction::OpenPanel(panel) => self.panels.open(panel),
                UiAction::ClosePanel => {
                    self.panels.close_top();
                }
                UiAction::TogglePanel(panel) => self.panels.toggle(panel),
                UiAction::SetValue(_value) => {
                    // Bound by the owning panel state machine (settings/inspector).
                }
                UiAction::Invoke(command) => self.invoke_command(command),
                UiAction::MenuRow(_row) => {
                    // In-game menu rows are handled by the menu state machine.
                }
                UiAction::ActivateControl(_id) => {
                    // Unmapped audited runtime control: registry binding lands with
                    // bench's control registry follow-up.
                }
                UiAction::Quit => self.quit = true,
                UiAction::ToggleHelp => self.panels.toggle(crate::ui::PanelKind::Help),
                UiAction::SelectSaveRow(row) => {
                    self.save_selected = row as usize;
                    self.refresh_save_entries();
                }
                UiAction::ToggleAutosaves => {
                    self.include_autosaves = !self.include_autosaves;
                    // The checkbox is the user setting `IncludeAutoSavesInLoadPanel`.
                    if let Some(path) = self.user_settings_path.clone() {
                        let mut settings = crate::user_settings::UserSettings::load(Some(path));
                        if settings.flag("Include autosaves") != self.include_autosaves
                            && let Some(index) = crate::user_settings::index_of("Include autosaves")
                        {
                            settings.toggle(index);
                        }
                    }
                    self.refresh_save_entries();
                }
                // `PelletPlacer.ChangeMaterial`: Plant and Meat are the two physical materials.
                UiAction::PelletMaterial => {
                    self.tool_settings.material = match self.tool_settings.material {
                        bibites_core::pellet::MaterialKind::Plant => {
                            bibites_core::pellet::MaterialKind::Meat
                        }
                        _ => bibites_core::pellet::MaterialKind::Plant,
                    };
                }
                // A pellet placer slider drag is followed by the window loop (`pellet_slide`).
                UiAction::PelletSlide(..) => {}
                // The tags list's scroll bar is followed by the window loop (`InfoState::drag_bar`).
                UiAction::InformationScroll(..) => {}
                UiAction::PickDropdownChoice(index) => self.pick_dropdown_choice(index),
                UiAction::SelectGene(index) => {
                    self.editor_gene = index as usize;
                }
                UiAction::AdjustGene(delta) => self.adjust_editor_gene(delta),
                UiAction::ScrollGene(delta) => {
                    let page = self.editor_gene_page as i32 + delta;
                    self.editor_gene_page = page.max(0) as usize;
                    self.editor_gene = self.editor_gene_page * 14;
                }
                UiAction::SelectBrainNode(index) => {
                    self.editor_prev_node = self.editor_node;
                    self.editor_node = index as usize;
                }
                UiAction::SelectSpecies(index) => self.select_species(index as usize),
                UiAction::SetLineageTab(tab) => self.lineage_tab = tab.min(3) as u8,
                // `SpeciesInfoPanel.EditSpeciesName`: the name becomes a text field.
                UiAction::SpeciesNameEdit => {
                    if let Some(name) = self.species_info_entry().map(|entry| entry.name.clone()) {
                        self.species_commit_edit();
                        self.species_ui.name = Some(name);
                    }
                }
                // A click into the notes field.
                UiAction::SpeciesNotes => {
                    if self.species_ui.notes.is_none()
                        && let Some(text) = self
                            .species_info_entry()
                            .map(|entry| entry.description.clone())
                    {
                        self.species_commit_edit();
                        self.species_ui.notes = Some(text);
                    }
                }
                UiAction::SpeciesParent => self.species_select_parent(),
                UiAction::SpeciesRoot => self.species_select_root(),
                UiAction::SpeciesSave => self.species_save(),
                UiAction::SpeciesPlace => self.species_place(),
                UiAction::SpeciesPrune => self.species_prune(),
                // `SpeciesPanel.EditBibite` opens the Library's Bibite Editor on the species' template.
                UiAction::SpeciesEdit => self.species_edit(),
                UiAction::SpeciesClose => self.select_species_info(None),
                UiAction::RebindHotkey(index) => {
                    self.hotkey_listening = Some(index as usize);
                    self.last_action = "press a key to bind".to_owned();
                }
                UiAction::ResetHotkeys => self.reset_hotkeys(),
                UiAction::AdjustChallengeParam(index, delta) => {
                    self.adjust_challenge_param(index as usize, delta);
                }
                UiAction::SetSettingsPage(page) => self.settings_page = page.min(2) as u8,
                UiAction::SelectWorkshopRow(row) => {
                    self.workshop_selected = row as usize;
                }
                UiAction::SelectChallengeRow(row) => {
                    self.challenge_scenario_selected = row as usize;
                }
                UiAction::SelectChampionRow(row) => {
                    self.champion_selected = row as usize;
                }
                UiAction::ToggleLineageSettings => {
                    self.lineage_settings_open = !self.lineage_settings_open;
                    self.lineage_settings_grab = None;
                }
                UiAction::LineageOption(index) => {
                    if let Some(option) = crate::lineage_settings::LineageOption::from_index(index)
                    {
                        self.lineage_toggle_option(option);
                    }
                }
                // `SpeciesPanel.SelectPanel(tree)`: the Mesh and Tree buttons of the top bar.
                UiAction::SelectLineagePanel(tree) => self.lineage_select_panel(tree),
                // `LineageSpeciesNode.OnPointerClick`: the species of the node is selected.
                UiAction::SelectLineageNode(species) => {
                    let id = self
                        .lineage_species
                        .iter()
                        .find(|entry| entry.id.value() == species)
                        .map(|entry| entry.id);
                    if let Some(id) = id {
                        self.select_species_info(Some(id));
                        self.last_action = format!("lineage species {species}");
                    }
                }
            }
        }
        // The Information panel shows the numbers of the moment it opens (an `OpenPanel` of any route).
        self.information.frame(
            self.panels.is_open(crate::ui::PanelKind::Information),
            &self.world,
            0.0,
        );
    }

    /// Starts the bibite placer with `template` (`BibitePlacer.PlaceBibitesFromTemplate`).
    pub fn start_bibite_placer_with(&mut self, template: TemplateSource) {
        self.template_pick = None;
        self.restore_placer_pause();
        self.clear_target();
        self.last_action = format!("placing {}", template.name);
        self.placer = Some(BibitePlacer { template });
    }

    /// Applies a named UI command.
    pub(crate) fn invoke_command(&mut self, command: crate::ui::ControlCommand) {
        use crate::ui::ControlCommand;
        match command {
            ControlCommand::TogglePause => {
                self.paused = !self.paused;
                self.accumulator = 0.0;
            }
            ControlCommand::Step => {
                self.paused = true;
                self.world.tick();
                self.sim_ticks += 1;
                self.accumulator = 0.0;
            }
            // The pause menu stays open under Settings / Save / Load / the Library: `UserSettingsManager.OpenPanel`,
            // `SaveGamePanel.OpenPanel`, `LoadGamePanel.OpenPanel` and `BibiteTemplateSelectorPanel.OpenPanel` (its `panelToHide`
            // is not set in either scene) leave `EscapePanel` active under them, and closing them shows it again.
            ControlCommand::OpenSettings => self.panels.open(crate::ui::PanelKind::Settings),
            ControlCommand::OpenMenu => self.open_escape_menu(),
            ControlCommand::ReturnToMenu => {
                self.close_pause_menu_for_good();
                self.return_to_menu = true;
            }
            ControlCommand::OpenWiki => {
                let url = "https://the-bibites.fandom.com/wiki/";
                let _ = if cfg!(windows) {
                    std::process::Command::new("cmd")
                        .args(["/C", "start", "", url])
                        .spawn()
                } else {
                    std::process::Command::new("xdg-open").arg(url).spawn()
                };
            }
            ControlCommand::OpenLibrary => self.panels.open(crate::ui::PanelKind::Library),
            ControlCommand::OpenAchievements => {
                self.panels.open(crate::ui::PanelKind::Achievements);
            }
            ControlCommand::OpenTools => self.panels.open(crate::ui::PanelKind::Tools),
            ControlCommand::OpenCredits => self.panels.open(crate::ui::PanelKind::Credits),
            ControlCommand::OpenLineage => {
                // `SpeciesPanel.OpenPanel` (cs:63): needs at least 5 species-log records.
                if self.world.species.n_records() < 5 {
                    self.last_action =
                        "Not enough data collected, try again in a few minutes".to_owned();
                    self.lineage_gate_popup = true;
                    return;
                }
                // `SpeciesPanel.OpenPanel` starts with `lineageSettingsPanel.ClosePanel()`.
                self.lineage_settings_open = false;
                // ... and calls `GlobalLineageManager.UpdateEffectiveSpeciesSpan()` (cs:74): the used span takes the species that are active now,
                // and the births after the panel closes are judged by it.
                self.world.species.refresh_span();
                self.refresh_lineage();
                // `SpeciesPanel.OpenPanel`: a tree or a mesh with nothing to draw (every species left out) says the
                // same and closes again.
                if !self.lineage_view.built() {
                    self.last_action =
                        "Not enough data collected, try again in a few minutes".to_owned();
                    self.lineage_gate_popup = true;
                    return;
                }
                // `speciesTabManager.SelectSpecies(null)`.
                self.select_species_info(None);
                self.panels.open(crate::ui::PanelKind::Lineage);
            }
            ControlCommand::OpenGraphs => self.panels.open(crate::ui::PanelKind::Graphs),
            ControlCommand::OpenInformation => {
                self.panels.open(crate::ui::PanelKind::Information);
            }
            ControlCommand::SelectParent(first) => {
                // `BibiteStatsPanel.SelectParent`: `UserControl.SelectTarget(genes.parent1 / parent2)`; a parent that is gone does nothing.
                let parents =
                    if let Some(record) = self.selected.and_then(|id| self.world.bibites.get(id)) {
                        Some((record.meta.parent1, record.meta.parent2))
                    } else {
                        self.selected_egg
                            .and_then(|id| self.world.eggs.get(id))
                            .map(|egg| (egg.meta.parent1, egg.meta.parent2))
                    };
                let parent = parents.and_then(|(one, two)| if first { one } else { two });
                if let Some(parent) = parent
                    && self.world.bibites.get(parent).is_some()
                {
                    self.select_bibite(parent);
                }
            }
            ControlCommand::InformationClose => {
                self.panels.close(crate::ui::PanelKind::Information);
            }
            ControlCommand::InformationToggleMode => self.information.toggle_mode(),
            ControlCommand::InformationSelectSpecies(row) => {
                let species = self
                    .information
                    .snapshot()
                    .and_then(|snapshot| snapshot.species.get(usize::from(row)))
                    .map(|row| row.id);
                if let Some(species) = species {
                    self.select_random_of_species(species);
                    if self.ctrl_held {
                        self.reselect = Some(Reselect::Species(species));
                    }
                }
            }
            ControlCommand::InformationSelectTag(index) => {
                let tag = self
                    .information
                    .snapshot()
                    .and_then(|snapshot| snapshot.tags.get(index as usize))
                    .map(|row| row.name.clone());
                if let Some(tag) = tag {
                    self.select_random_of_tag(&tag);
                    if self.ctrl_held {
                        self.reselect = Some(Reselect::Tag);
                        self.reselect_tag = Some(tag);
                    }
                }
            }
            ControlCommand::GraphsScaleDown => {
                self.graphs_scale = self.graphs_scale.saturating_sub(1);
            }
            ControlCommand::GraphsScaleUp => {
                self.graphs_scale = (self.graphs_scale + 1).min(self.deepest_graphs_scale());
            }
            ControlCommand::OpenSpecies => self.panels.open(crate::ui::PanelKind::Species),
            ControlCommand::OpenSavePanel => self.open_save_panel(),
            ControlCommand::OpenLoadPanel => {
                self.refresh_save_entries();
                self.panels.open(crate::ui::PanelKind::LoadGame);
            }
            ControlCommand::OpenScenarioPicker => {
                self.panels.open(crate::ui::PanelKind::ScenarioPicker);
            }
            ControlCommand::OpenScenarioEditor => self.open_scenario_editor(),
            ControlCommand::EditorApply => self.apply_editor_settings(),
            ControlCommand::EditorSave => self.save_editor_scenario(),
            ControlCommand::EditorCancel => {
                self.editor_settings = None;
                self.editor_dirty = false;
                self.panels.close(crate::ui::PanelKind::ScenarioEditor);
            }
            ControlCommand::EditorAddZone => self.editor_add_zone(),
            ControlCommand::EditorRemoveZone => self.editor_remove_zone(),
            ControlCommand::OpenGeneEditor => self.open_gene_editor(),
            ControlCommand::OpenBrainEditor => self.open_brain_editor(),
            ControlCommand::EditorRandomize => self.editor_randomize_genome(),
            ControlCommand::EditorMutate => self.editor_mutate_gene(),
            ControlCommand::EditorAddNode => self.editor_add_node(),
            ControlCommand::EditorRemoveNode => self.editor_remove_node(),
            ControlCommand::EditorAddSynapse => self.editor_add_synapse(),
            ControlCommand::SpeciesToggleFavorite => self.species_toggle_favorite(),
            ControlCommand::SpeciesSelectRandomMember => self.species_select_random_member(),
            ControlCommand::EditorCycleNodeType => self.editor_cycle_node_type(),
            ControlCommand::EditorWeightUp => self.editor_edit_synapse(SynapseEdit::Weight(0.1)),
            ControlCommand::EditorWeightDown => self.editor_edit_synapse(SynapseEdit::Weight(-0.1)),
            ControlCommand::EditorToggleSynapse => self.editor_edit_synapse(SynapseEdit::Toggle),
            ControlCommand::EditorRemoveSynapse => self.editor_edit_synapse(SynapseEdit::Remove),
            ControlCommand::EditorBiasUp => self.editor_adjust_bias(1.0),
            ControlCommand::EditorBiasDown => self.editor_adjust_bias(-1.0),
            ControlCommand::EditorValidate => self.editor_validate_brain(),
            ControlCommand::EditorSaveTemplate => self.editor_save_template(),
            ControlCommand::EditorLoadTemplate => self.editor_load_template(),
            ControlCommand::EditorAnchorNode => self.editor_anchor_node(),
            ControlCommand::EditorClearAnchors => self.editor_anchors.clear(),
            // `ChallengeTrackerPanel.Retry` (cs:91-100) asks before throwing away a
            // running challenge's progress.
            ControlCommand::ChallengeRestart
                if self.challenge.as_ref().is_some_and(|session| {
                    session.state != bibites_core::world::ChallengeState::Ended
                }) =>
            {
                self.confirm_dialog = Some(ConfirmKind::RestartChallenge);
                self.last_action = "confirm: restart challenge?".to_owned();
            }
            ControlCommand::ChallengeRestart if self.challenge_setup.is_some() => {
                self.restart_challenge();
            }
            ControlCommand::StartChallenge | ControlCommand::ChallengeRestart => {
                if self.challenge_scenarios.is_empty() && self.champion_templates.is_empty() {
                    self.open_challenge_picker();
                } else {
                    self.start_local_challenge();
                }
            }
            ControlCommand::OpenChallengePicker => self.open_challenge_picker(),
            ControlCommand::OpenWorkshop => {
                self.refresh_workshop();
                self.panels.open(crate::ui::PanelKind::Workshop);
            }
            ControlCommand::WorkshopRefresh => self.refresh_workshop(),
            ControlCommand::WorkshopOnline => {
                self.last_action =
                    "Steam/online Workshop is not available in this build".to_owned();
            }
            ControlCommand::WorkshopRename => self.rename_workshop_selected(),
            ControlCommand::WorkshopExport => self.export_workshop_selected(),
            ControlCommand::WorkshopDelete => self.delete_workshop_selected(),
            ControlCommand::ChallengeSaveParams => self.save_challenge_params(),
            ControlCommand::UnsupportedControl => {
                self.last_action = "control is not available in this build".to_owned();
            }
            ControlCommand::OpenFolder => {
                let path = self.storage.scenarios_dir();
                // SPEC-066 D2: created when nothing was saved there yet.
                let _ = std::fs::create_dir_all(&path);
                self.last_action = match open_folder_in_os(&path) {
                    Ok(folder) => format!("opened {}", folder.display()),
                    Err(message) => message,
                };
            }
            ControlCommand::ScrollList => {
                self.list_scroll = self.list_scroll.wrapping_add(1);
                self.last_action = format!("list scroll {}", self.list_scroll);
            }
            ControlCommand::ChallengeTrackerClose => {
                self.panels.close(crate::ui::PanelKind::ChallengeTracker);
            }
            ControlCommand::ChallengeContinue => self.continue_as_scenario(),
            ControlCommand::ChallengeReturnToMenu => self.challenge_return_to_menu(),
            ControlCommand::SaveWorld => self.save_world(false),
            ControlCommand::QuickSave => self.save_world(true),
            ControlCommand::QuickLoad => self.load_quick_save(),
            ControlCommand::SpawnBibite => self.spawn_bibite_at_cursor(),
            // `BibiteStatsPanel.KillCurrentBibite` does nothing in a challenge.
            ControlCommand::KillSelected if self.challenge_is_running() => {}
            ControlCommand::KillSelected => self.kill_selected(),
            ControlCommand::RequestKill => self.request_kill(ConfirmKind::KillSelected),
            ControlCommand::RequestKillHalf => self.request_kill(ConfirmKind::KillHalf),
            ControlCommand::SelectRandomChild => self.select_random_child(),
            ControlCommand::AddDefaultBibite => {
                // `DefaultBibitesPanel.AddBibiteButtonPressed`: the template selector opens; the
                // window loop turns the Library overlay into a picker and hands the file back.
                self.template_pick = Some(TemplateUse::DefaultBibite);
                self.panels.open(crate::ui::PanelKind::Library);
            }
            ControlCommand::LoadBibite => self.begin_bibite_placer(),
            ControlCommand::ClosePlacer => self.close_placer(),
            ControlCommand::EditPlacerTag => {
                if self.placer.is_some() && self.placer_options.tagging == Tagging::CustomTagging {
                    self.tag_edit = Some(self.placer_options.tag.clone());
                    self.tag_edit_is_placer = true;
                }
            }
            ControlCommand::RequestClearDefaultBibites => {
                // The button is disabled while the list is empty.
                if !self.world.bibite_spawns.is_empty() {
                    self.confirm_dialog = Some(ConfirmKind::ClearDefaultBibites);
                }
            }
            ControlCommand::DeleteDefaultBibite(index) => {
                self.delete_default_bibite(usize::from(index));
            }
            ControlCommand::ToggleZonePreview => self.zone_preview_open = !self.zone_preview_open,
            ControlCommand::AddZone => self.add_zone(),
            ControlCommand::RequestClearZones => {
                // The button is disabled while the list is empty.
                if self.world.zones.explicit_count() > 0 {
                    self.confirm_dialog = Some(ConfirmKind::ClearZones);
                }
            }
            ControlCommand::DeleteZone(index) => {
                if usize::from(index) < self.world.zones.explicit_count() {
                    self.confirm_dialog = Some(ConfirmKind::DeleteZone(usize::from(index)));
                }
            }
            ControlCommand::AddZoneGroup => self.add_zone_group(),
            // The game wires this button to `ZonesEditorPanel.DeleteAllZoneGroups`, a method that does not exist: nothing happens there either.
            ControlCommand::ClearZoneGroups => {
                self.last_action =
                    "Remove All of the Zone Groups list does nothing in the game".to_owned();
            }
            ControlCommand::DeleteZoneGroup(index) => self.delete_zone_group(usize::from(index)),
            ControlCommand::RerollZoneGroup(index) => self.reroll_zone_group(usize::from(index)),
            ControlCommand::OpenAnimatorCreator => self.open_animator_creator(),
            ControlCommand::SubmitAnimatorCreator => self.submit_animator_creator(),
            ControlCommand::CloseAnimatorCreator => self.close_animator_creator(),
            ControlCommand::RequestClearAnimators => {
                // The button is disabled while the list is empty.
                if !self.world.settings_changers.is_empty() {
                    self.confirm_dialog = Some(ConfirmKind::ClearAnimators);
                }
            }
            ControlCommand::DeleteAnimator(index) => {
                if usize::from(index) < self.world.settings_changers.len() {
                    self.confirm_dialog = Some(ConfirmKind::DeleteAnimator(usize::from(index)));
                }
            }
            ControlCommand::RemoveAnimatorBase(changer, base) => {
                self.remove_animator_base(usize::from(changer), usize::from(base));
            }
            ControlCommand::RemoveAnimatorPoint(changer, point) => {
                self.animator_remove_point(usize::from(changer), usize::from(point));
            }
            ControlCommand::RemoveTool => self.remove_selected_tool(),
            // `GUIManager.OpenBibitePanel(ExpendedBrainPanel)`.
            ControlCommand::OpenExpandedBrain => self.open_expanded_brain(),
            ControlCommand::OpenBrainHelp => {
                // `GameManager.brainHelp`.
                self.pending_url = Some(
                    "https://drive.google.com/open?id=1-6AyPj3MMdWPcam4Uq-2ofupDO9vKrZP".to_owned(),
                );
            }
            ControlCommand::OpenLineageOfSelected => {
                // `SpeciesPanel.OpenAndSelectSpecies`: opens the species panel (with its
                // "not enough data" gate) and picks the selected bibite's species.
                let species = self.selection.as_ref().and_then(|panel| panel.species_id);
                self.invoke_command(ControlCommand::OpenLineage);
                if self.panels.is_open(crate::ui::PanelKind::Lineage)
                    && let Some(species) = species
                    && let Some(index) = self
                        .lineage_species
                        .iter()
                        .position(|entry| entry.id.value() == species)
                {
                    self.select_species(index);
                }
            }
            ControlCommand::EditSpeciesTag => {
                // `BibiteStatsPanel.EditSpeciesTag` (not in a challenge).
                if !self.challenge_is_running() && self.target_is_bibite_or_egg() {
                    self.tag_edit = Some(self.target_tag().unwrap_or_default());
                }
            }
            ControlCommand::OpenEscapeMenu => {
                if !self.panels.is_open(crate::ui::PanelKind::Escape) {
                    self.open_escape_menu();
                }
            }
            ControlCommand::RequestRemoveHalfPellets => {
                self.confirm_dialog = Some(ConfirmKind::RemoveHalfPellets);
                self.last_action = "confirm: remove half of the pellets?".to_owned();
            }
            ControlCommand::Confirm => self.confirm_pending(),
            // `WarningHandle.Cancel`: nothing is remembered, whatever the checkbox said.
            ControlCommand::Cancel => {
                self.confirm_dialog = None;
                self.confirm_do_not_show = false;
            }
            ControlCommand::DismissError => {
                if !self.error_popups.is_empty() {
                    self.error_popups.remove(0);
                }
            }
            ControlCommand::ToggleDoNotShowAgain => {
                if self
                    .confirm_dialog
                    .as_ref()
                    .is_some_and(|kind| kind.warning().is_some())
                {
                    self.confirm_do_not_show = !self.confirm_do_not_show;
                }
            }
            ControlCommand::ResetWarnings => self.reset_warnings(),
            // An egg saves through the same dialog (`SaveBibiteOrEgg`).
            ControlCommand::SaveEggs => self.open_save_dialog(),
            ControlCommand::AbortEggs => {
                let ids: Vec<_> = self.world.eggs.ids().collect();
                let mut aborted = 0;
                for id in ids {
                    if self.world.abort_egg(id) {
                        aborted += 1;
                    }
                }
                self.last_action = format!("aborted {aborted} egg(s)");
                self.refresh_overlay(1.0);
            }
            ControlCommand::SetTag => {
                let tag = self.tag_draft.clone();
                self.set_selected_tag(&tag);
            }
            ControlCommand::ClearTag => {
                self.tag_draft.clear();
                self.egg_tag_draft.clear();
                self.set_selected_tag("");
            }
            ControlCommand::SaveAs => self.save_panel_save(),
            ControlCommand::LoadSelectedSave => self.load_selected_save(),
            ControlCommand::DeleteSave => self.delete_selected_save(),
            ControlCommand::SelectTool(tool) => {
                // `PelletPlacer.OpenPanel`: the target is dropped and selection stops while it is
                // open.
                if tool == crate::ui::ToolKind::Pellet {
                    self.clear_target();
                }
                self.tool = tool;
                self.last_action = format!("tool: {tool:?}");
            }
            ControlCommand::ClosePellets => self.tool = crate::ui::ToolKind::Inspect,
            ControlCommand::ApplySettings => {
                self.apply_user_preferences();
                self.persist_settings(false);
            }
            ControlCommand::ResetSettings => {
                self.prefs = bibites_io::storage::UserPreferences::default();
                self.apply_user_preferences();
                self.persist_settings(true);
            }
            ControlCommand::SelectionClose => self.multi = None,
            ControlCommand::SelectionKill => self.kill_multi_selection(),
            ControlCommand::SelectionLay => {
                if let Some(multi) = self.multi.as_ref() {
                    let laid = multi.lay_eggs(&mut self.world);
                    self.last_action = format!("laid {laid} egg(s)");
                    self.refresh_overlay(1.0);
                }
            }
            ControlCommand::SelectionRemoveKind(index) => {
                if let (Some(multi), Some(kind)) = (
                    self.multi.as_mut(),
                    crate::selection::Kind::from_index(index),
                ) {
                    multi.remove_kind(kind, &self.world);
                }
            }
            ControlCommand::SelectionRemoveSpecies(raw) => {
                if let Some(multi) = self.multi.as_mut() {
                    multi.remove_species(SpeciesId::new(raw), &self.world);
                }
            }
            // `LayEggFromCurrentBibite` / `ReviveCorpse` are disabled in a challenge.
            ControlCommand::LayEggs | ControlCommand::ReviveSelected
                if self.challenge_is_running() => {}
            ControlCommand::LayEggs => {
                if self.multi.is_some() {
                    // `UserControl.Update`: Insert lays on the multi-selection when there is one.
                    self.invoke_command(ControlCommand::SelectionLay);
                } else if let Some(id) = self.selected
                    && self.world.bibites.get(id).is_some_and(|r| !r.body.dead)
                {
                    // `GUIManager.LayEggIfBibite`: a living bibite only.
                    let laid = self.world.lay_egg_once(id);
                    self.last_action = format!("laid {laid} egg(s)");
                    self.refresh_overlay(1.0);
                }
            }
            ControlCommand::ReviveSelected => {
                if let Some(id) = self.selected {
                    let revived = self.world.revive_bibite(id);
                    self.last_action = format!("revive {revived}");
                    self.refresh_overlay(1.0);
                }
            }
            ControlCommand::SaveSelected => self.open_save_dialog(),
            ControlCommand::SaveDialogConfirm => self.confirm_save_dialog(),
            ControlCommand::SaveDialogCancel => self.close_save_dialog(),
            // `BibiteStatsPanel` EDIT opens the bibite editor on the selection (it
            // does not save a template; SAVE does that).
            ControlCommand::EditSelected => {
                if self.selected.is_some() {
                    self.open_template_editor_for_selection();
                } else {
                    self.last_action = "edit: no selection".to_owned();
                }
            }
            ControlCommand::Quit => self.quit = true,
        }
    }

    /// World units per screen pixel at the current zoom.
    pub(super) fn world_units_per_pixel(&self) -> f32 {
        let height = self.camera.screen.y.max(1.0);
        crate::render::zoom_to_ortho(self.camera.zoom, height) / (height / 2.0)
    }

    /// `RulerHandle.UpdateSize` (cs:68-90): keeps the bar between 100 and 200
    /// pixels by stepping its world length one decade-aware step per update.
    pub(super) fn update_ruler(&mut self) {
        let per_pixel = self.world_units_per_pixel();
        if !per_pixel.is_finite() || per_pixel <= 0.0 {
            return;
        }
        let width_px = self.ruler_target / per_pixel;
        let leading = (f64::from(self.ruler_target)
            / 10.0_f64.powi(f64::from(self.ruler_target).log10().floor() as i32))
            as i32;
        if width_px > 200.0 {
            if leading <= 1 {
                self.ruler_scale /= 10.0;
            }
            self.ruler_target -= self.ruler_scale;
        } else if width_px < 100.0 {
            self.ruler_target += self.ruler_scale;
            if leading >= 9 {
                self.ruler_scale *= 10.0;
            }
        }
        self.ruler_target = self.ruler_target.max(1e-6);
    }

    /// Ruler bar length in screen pixels.
    #[must_use]
    pub fn ruler_pixels(&self) -> f32 {
        let per_pixel = self.world_units_per_pixel();
        if per_pixel > 0.0 && per_pixel.is_finite() {
            (self.ruler_target / per_pixel).clamp(0.0, 4_000.0)
        } else {
            0.0
        }
    }
}

/// The folder `path` as the file manager is given it (SPEC-043 D3): an existing folder, made absolute (`explorer` opens a relative path against its
/// own working folder, not the game's), without the `\\?\` prefix that `canonicalize` puts on Windows paths and `explorer` does not take.
pub(crate) fn folder_for_file_manager(
    path: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    if !path.is_dir() {
        return Err(format!("Folder not found: {}", path.display()));
    }
    let absolute = std::path::absolute(path)
        .map_err(|error| format!("Cannot open {}: {error}", path.display()))?;
    let text = absolute.to_string_lossy();
    Ok(match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => std::path::PathBuf::from(rest),
        _ => absolute.clone(),
    })
}

#[cfg(test)]
thread_local! {
    /// What the file manager would have been asked to open on this thread.
    pub(crate) static OPENED_FOLDERS: std::cell::RefCell<Vec<std::path::PathBuf>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Opens a folder in the platform file manager (`LoadGamePanel.OpenSaveFolder` and its kin), through the one launcher of `bibites-io` (SPEC-043 D1).
/// Returns the folder opened, or the message to show when it could not be (D2: never swallowed). Tests never start a program.
pub(crate) fn open_folder_in_os(path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let folder = folder_for_file_manager(path)?;
    #[cfg(test)]
    OPENED_FOLDERS.with(|opened| opened.borrow_mut().push(folder.clone()));
    #[cfg(not(test))]
    bibites_io::storage::open_in_file_manager(&folder)
        .map_err(|error| format!("Cannot open {}: {error}", folder.display()))?;
    Ok(folder)
}

/// Whether `cursor` (window px) is over the inspector's 450 x 460 panel, which hangs from the top right corner of the canvas at the UI's own scale
/// (`UiFrame::scaler`: the height / width ratio and the UI scale of the settings; SPEC-039 had it at `screen.y / 1080` only).
#[must_use]
pub(crate) fn inspector_wheel_zone(screen: Vec2, cursor: Vec2) -> bool {
    let scale = crate::ui::UiFrame::scaler(screen.x, screen.y);
    cursor.x > screen.x - 450.0 * scale && cursor.y < 460.0 * scale
}

#[cfg(test)]
mod open_folder_tests {
    use super::{folder_for_file_manager, open_folder_in_os};

    /// SPEC-043 T2, T4: a missing folder is a message; an existing one is absolute and has no `\\?\` prefix.
    #[test]
    fn the_file_manager_gets_an_absolute_existing_folder_or_a_message() {
        let missing = std::path::Path::new("no-such-folder-spec-043");
        let message = open_folder_in_os(missing).expect_err("a missing folder is not opened");
        assert!(message.contains("Folder not found"), "{message}");
        let here = folder_for_file_manager(std::path::Path::new(".")).expect("the working folder");
        assert!(here.is_absolute(), "{}", here.display());
        let canonical = std::fs::canonicalize(".").expect("canonical");
        let given = folder_for_file_manager(&canonical).expect("the canonical folder");
        assert!(
            !given.to_string_lossy().starts_with(r"\\?\"),
            "{}",
            given.display()
        );
        assert!(given.is_dir());
    }
}
