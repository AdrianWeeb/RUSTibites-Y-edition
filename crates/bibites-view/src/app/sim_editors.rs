use super::*;

impl App {
    /// Starts the simulation thread (`--sim-thread`). From then on a frame that only watches runs without the world: the world
    /// moves to the thread, which ticks it and publishes what the window draws (see [`crate::sim_thread`]).
    pub fn enable_sim_thread(&mut self) {
        let root = self.assets.as_ref().map(|assets| assets.root.clone());
        self.sim = Some(crate::sim_thread::SimThread::spawn(root));
    }

    /// Whether the real world is on the simulation thread (`world` is a husk with its settings).
    #[must_use]
    pub fn world_away(&self) -> bool {
        self.world_away
    }

    /// Whether the app is in a state where frames can go on without the world: it only watches. Anything that looks at or
    /// changes the world's content (a panel, a selection, a tool, a placer, a challenge, a pause...) needs the world.
    pub(super) fn watching_only(&self) -> bool {
        self.sim.is_some()
            && !self.paused
            && self.panels.top().is_none()
            && self.tool == crate::ui::ToolKind::Inspect
            && self.placer.is_none()
            && self.selected.is_none()
            && self.selected_egg.is_none()
            && self.selected_tool.is_none()
            && self.selected_zone.is_none()
            && !self.selected_autopan
            && !self.follow_selected
            && self.multi.is_none()
            && self.challenge.is_none()
            && self.challenge_params.is_none()
            && self.dropdown_open.is_none()
            && self.confirm_dialog.is_none()
            && self.save_dialog.is_none()
            && self.scenario_saver.is_none()
            && self.value_edit.is_none()
            && self.tag_edit.is_none()
            && self.zone_name_edit.is_none()
            && self.hotkey_listening.is_none()
            && self.template_pick.is_none()
            && self.reselect.is_none()
            && self.drag.is_none()
            && self.panel_pause.is_none()
            && self.escape_pause.is_none()
            && !self.inspector_visible()
            // The toolbar's hover panels list the world's zones, groups and spawns.
            && !self.toolbar.iter().any(|panel| panel.open)
            && !self.lineage_gate_popup
    }

    /// Whether this frame's input can be handled without the world: the camera's keys, wheel and drags, and the toggles of what
    /// is drawn. A click, a typed key, a hotkey that acts on a bibite or the world needs it.
    #[must_use]
    pub fn light_input(raw: &FrameInput) -> bool {
        !raw.primary_down
            && !raw.primary_pressed
            && !raw.primary_released
            && !raw.toggle_pause
            && !raw.step
            && !raw.fit
            && !raw.fit_bibites
            && !raw.reset_view
            && raw.digit.is_none()
            && !raw.quit
            && !raw.select_random_bibite
            && !raw.select_high_generation
            && !raw.select_oldest
            && !raw.select_random_egg
            && !raw.select_random_zone
            && !raw.select_autopanner
            && !raw.quick_save
            && !raw.brain_sort_keys.iter().any(|down| *down)
            && !raw.brain_hidden_down
            && !raw.lay_egg
            && !raw.kill_target
            && !raw.camera_home
            && !raw.undo
            && !raw.redo
            && !raw.copy_tag
            && !raw.paste_tag
            && !raw.backspace
            && !raw.enter
    }

    /// Decides where the world is for this frame: on the simulation thread after a few frames that only watched, back in the
    /// app (waiting for the tick in progress, at most) as soon as one frame needs it. Call before the frame's UI and input.
    pub fn frame_world(&mut self, raw: &FrameInput) {
        if self.sim.is_none() {
            return;
        }
        let light = self.watching_only() && Self::light_input(raw) && !self.world_wanted;
        if !light {
            self.light_streak = 0;
            self.ensure_world_home();
            return;
        }
        self.light_streak = self.light_streak.saturating_add(1);
        if !self.world_away
            && self.light_streak >= LIGHT_FRAMES_BEFORE_AWAY
            && self.sim.as_mut().is_some_and(|sim| sim.is_ready())
        {
            self.send_world_away();
        }
    }

    /// Hands the world to the simulation thread; `world` becomes a husk with its settings.
    pub(super) fn send_world_away(&mut self) {
        let husk = crate::sim_thread::husk_like(&self.world);
        let mut world = std::mem::replace(&mut self.world, husk);
        self.accumulator = 0.0;
        // The thread follows the engine speed as it changes; the mode is set here (the Settings screens that change it take the world
        // home first).
        world.set_slow_motion(self.slow_motion);
        let _ = world.set_speed(self.engine_speed().clamp(MIN_SPEED, MAX_SPEED));
        // Until the thread publishes its first snapshot the window shows what it drew last, with the numbers of the world as
        // it leaves (the husk would read as an empty world with the clock at zero).
        let seed = std::sync::Arc::new(crate::sim_thread::Snapshot {
            seq: 0,
            scene: self.scene.clone(),
            sim_time: world.simulated_time(),
            tick: world.clock.tick(),
            hud: self.hud.clone(),
            hover: self
                .scene_request()
                .hover
                .map(|point| crate::sim_thread::hover_answer(&world, point)),
            pellets: world.pellets.len(),
            bibites: world.bibites.len(),
        });
        let request = self.scene_request();
        let engine = self.engine_speed();
        let Some(sim) = self.sim.as_mut() else {
            self.world = world;
            return;
        };
        if sim.is_running() {
            self.world = world;
            return;
        }
        sim.set_engine(engine);
        sim.set_request(request);
        sim.clear_snapshot();
        self.sim_ticks_seen = sim.ticks();
        self.worker_counted_at = self.wall_time;
        self.sim_steps_seen = sim.steps();
        sim.run(Box::new(world));
        self.world_away = true;
        self.snapshot = Some(seed);
    }

    /// After the frame's input is handled: a state that needs the world (a panel that opened under the pointer, a selection...)
    /// brings it home before the frame is simulated and drawn.
    pub fn settle_world(&mut self) {
        if self.world_away && !self.watching_only() {
            self.light_streak = 0;
            self.ensure_world_home();
        }
    }

    /// Takes the world back from the simulation thread (it finishes the tick it is in) if it has it.
    pub fn ensure_world_home(&mut self) {
        self.join_overlapped_ticks();
        if !self.world_away {
            return;
        }
        let Some(sim) = self.sim.as_mut() else {
            return;
        };
        let world = sim.reclaim();
        self.world = *world;
        self.world_away = false;
        self.world_wanted = false;
        self.snapshot = None;
        self.accumulator = 0.0;
        self.count_worker_ticks();
        // The auto-panner moves with every tick of the world (`AutoPanner.FixedUpdate`), the ones of the time away included;
        // it needs the world's zones, so it takes its steps now.
        let owed = std::mem::take(&mut self.autopan_owed).min(AUTOPAN_CATCH_UP_LIMIT);
        let fixed = self.world.settings.fixed_dt();
        for _ in 0..owed {
            self.step_autopan(fixed);
        }
        self.hud = HudInfo::collect(&mut self.world);
    }

    /// Counts the ticks the simulation thread has run since the last count (for the ticks per second and the autosave).
    pub(super) fn count_worker_ticks(&mut self) -> u64 {
        let Some(sim) = self.sim.as_ref() else {
            return 0;
        };
        let total = sim.ticks();
        let steps_total = sim.steps();
        let delta = total.saturating_sub(self.sim_ticks_seen);
        self.sim_ticks_seen = total;
        let steps = steps_total.saturating_sub(self.sim_steps_seen);
        self.sim_steps_seen = steps_total;
        self.sim_ticks += delta;
        self.autopan_owed += delta;
        // `TimeKeeper.FixedUpdate` counts steps: the ticks' own in the game's slow motion (SPEC-035 D4).
        let step = self.step_dt(self.engine_speed().clamp(MIN_SPEED, MAX_SPEED));
        // They ran since the last count: counted over that time, not all at the moment of this frame (SPEC-044).
        self.time_keeper.fixed_ticks_spread(
            self.worker_counted_at,
            self.wall_time,
            u32::try_from(steps.min(10_000)).unwrap_or(10_000),
            step,
        );
        self.worker_counted_at = self.wall_time;
        delta
    }

    /// What the simulation thread draws for the window.
    pub(super) fn scene_request(&self) -> crate::sim_thread::SceneRequest {
        crate::sim_thread::SceneRequest {
            camera: self.camera,
            selected: self.selected,
            options: self.draw_options(),
            tool_view: self.tool_view(),
            hover: Some(self.camera.screen_to_world(self.cursor)),
        }
    }

    /// The frame of an app whose world is on the simulation thread: the camera, the numbers of the time panel, the HUD from the
    /// newest snapshot. Nothing here reads the world.
    pub(super) fn advance_light(&mut self, frame_dt: f32) {
        // A tick that panicked on the thread took the world with it: end the window as a tick in the loop would have.
        assert!(
            !self.sim.as_ref().is_some_and(|sim| sim.has_died()),
            "the simulation thread died (a tick panicked, see the message above)"
        );
        self.wall_time += f64::from(frame_dt.max(0.0));
        let dt = frame_dt.clamp(0.0, 0.25);
        self.update_ruler();
        self.update_zoom(dt);
        self.count_worker_ticks();
        let engine = self.engine_speed();
        let request = self.scene_request();
        if let Some(sim) = self.sim.as_ref() {
            sim.set_engine(engine);
            sim.set_request(request);
            if let Some(snapshot) = sim.latest()
                && self
                    .snapshot
                    .as_ref()
                    .is_none_or(|old| old.seq != snapshot.seq)
            {
                self.hud = snapshot.hud.clone();
                self.snapshot = Some(snapshot);
            }
        }
        self.last_tick_secs = 0.0;
        // `TimeKeeper.Update` hands each measured frame rate to `TimeController.CheckMinFPS`.
        if let Some(present_fps) = self.time_keeper.render_frame(self.wall_time, false) {
            self.check_min_fps(present_fps);
        }
        self.fps = self.time_keeper.fps().round() as i32;
    }

    /// The display list to draw this frame: the simulation thread's newest while the world is away, the app's own otherwise.
    #[must_use]
    pub fn drawn_scene(&self) -> &Scene {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => &snapshot.scene,
            _ => &self.scene,
        }
    }

    /// Live pellets and bibites, from the snapshot while the world is away.
    #[must_use]
    pub fn frame_counts(&self) -> (usize, usize) {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => (snapshot.pellets, snapshot.bibites),
            _ => (self.world.pellets.len(), self.world.bibites.len()),
        }
    }

    /// The time scale the simulation really runs at (`engineTimeScale`, what Unity's `Time.timeScale` is): the slider's target,
    /// slowed down by the minimum-FPS governor when the frame rate fell under the player's minimum.
    #[must_use]
    pub fn engine_speed(&self) -> f32 {
        self.speed * self.engine_fraction
    }

    /// Hands the slow-motion mode and the engine speed to the world before its ticks (SPEC-035 D4): `Time.timeScale` is the engine scale,
    /// and in the game's slow motion it sets the steps' length.
    pub(super) fn sync_slow_motion(&mut self, engine: f32) {
        self.world.set_slow_motion(self.slow_motion);
        let _ = self.world.set_speed(engine.clamp(MIN_SPEED, MAX_SPEED));
    }

    /// The length of the steps the time panel counts (`Time.fixedDeltaTime`): `1 / sim_tps`, or `speed / sim_tps` in the game's slow motion
    /// below 1x (the world's step, bit for bit: `base * speed`).
    pub(super) fn step_dt(&self, speed: f32) -> f32 {
        let fixed = self.world.settings.fixed_dt();
        if self.slow_motion == SlowMotionMode::Vanilla && speed < 1.0 {
            fixed * speed
        } else {
            fixed
        }
    }

    /// Sets the time slider's target (`TimeController.SetTarget`): the engine scale follows at once when it is lowered or
    /// when there is no minimum FPS, and is left to the governor when it is raised.
    pub fn set_target_speed(&mut self, speed: f32) {
        let engine = self.engine_speed();
        let target = speed.clamp(MIN_SPEED, MAX_SPEED);
        self.speed = target;
        let engine = crate::time_keeper::engine_scale_after_target(
            engine,
            target,
            self.prefs.min_fps,
            self.time_keeper.first_update(),
            self.time_keeper.fps(),
            self.paused,
        );
        self.engine_fraction = (engine / target).clamp(0.0, 1.0);
    }

    /// `TimeController.CheckMinFPS` after a measurement of the frame rate.
    pub(super) fn check_min_fps(&mut self, present_fps: f32) {
        let present_fps = self.frame_rate_for_governor(present_fps);
        if let Some(engine) = crate::time_keeper::min_fps_scale(
            self.engine_speed(),
            self.speed,
            present_fps,
            self.prefs.min_fps,
            self.paused,
        ) {
            self.engine_fraction = (engine / self.speed).clamp(0.0, 1.0);
        }
    }

    /// Time-speed slider position `0..=1` of `speed` (`LogFloatSettingSlider(targetTimeScale, 5)`:
    /// default 1, range 0.1..100, so the slider space is `log5(v)`).
    #[must_use]
    pub fn speed_fraction(speed: f32) -> f32 {
        let (min, max) = (
            (0.1_f32).ln() / 5.0_f32.ln(),
            (100.0_f32).ln() / 5.0_f32.ln(),
        );
        let position = if speed > 0.0 {
            speed.ln() / 5.0_f32.ln()
        } else {
            min
        };
        ((position - min) / (max - min)).clamp(0.0, 1.0)
    }

    /// Moves the time-speed slider to the cursor (`x` in screen px); moving it resumes play
    /// (`TimeController.SetTarget` -> `ForcePlay`).
    pub fn speed_slide(&mut self, track: (f32, f32), cursor_x: f32) {
        let span = track.1 - track.0;
        if span <= 0.0 {
            return;
        }
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        let fraction = ((x - track.0) / span).clamp(0.0, 1.0);
        let (min, max) = (
            (0.1_f32).ln() / 5.0_f32.ln(),
            (100.0_f32).ln() / 5.0_f32.ln(),
        );
        let position = min + fraction * (max - min);
        let speed = if fraction <= 0.0 {
            MIN_SPEED
        } else {
            5.0_f32.powf(position)
        };
        self.set_target_speed(speed);
        self.paused = false;
    }

    /// Applies an edit of the dynamic panel to a copy of the world settings and installs it.
    pub(super) fn dyn_edit(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut bibites_core::settings::SimSettings) -> bool,
    ) {
        let before = self.world.settings.clone();
        let mut settings = before.clone();
        if !edit(&mut settings) {
            return;
        }
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.last_action = format!("{label} updated");
                if self.suppress_history {
                    return;
                }
                let after = self.world.settings.clone();
                if self.dyn_panel.drag.is_some() || self.dyn_panel.material_drag.is_some() {
                    // A drag is one action: keep the settings it started from.
                    match &mut self.undo_drag {
                        Some(UndoAction::Settings(pair)) => pair.1 = after,
                        _ => {
                            self.flush_undo_drag();
                            self.undo_drag = Some(UndoAction::Settings(Box::new((before, after))));
                        }
                    }
                } else {
                    self.flush_undo_drag();
                    self.undo
                        .push(UndoAction::Settings(Box::new((before, after))));
                }
            }
            Err(error) => self.last_action = format!("{label}: {error}"),
        }
    }

    /// Closes the action a finished slider drag made.
    pub(super) fn flush_undo_drag(&mut self) {
        if let Some(action) = self.undo_drag.take() {
            self.undo.push(action);
        }
    }

    /// A control of a zone item changed the zone's settings: the edit joins the history (a slider
    /// drag counts once, as the game's `ChangeSettingHandleAction` does for the zone's settings).
    pub(super) fn record_zone_edit(
        &mut self,
        before: bibites_core::settings::ZoneSettings,
        after: bibites_core::settings::ZoneSettings,
    ) {
        if before == after || self.suppress_history {
            return;
        }
        let id = after.zone_id;
        if self.dyn_panel.zone_drag.is_some() {
            match &mut self.undo_drag {
                Some(UndoAction::Zone {
                    id: held,
                    after: latest,
                    ..
                }) if *held == id => **latest = after,
                _ => {
                    self.flush_undo_drag();
                    self.undo_drag = Some(UndoAction::Zone {
                        id,
                        before: Box::new(before),
                        after: Box::new(after),
                    });
                }
            }
        } else {
            self.flush_undo_drag();
            self.undo.push(UndoAction::Zone {
                id,
                before: Box::new(before),
                after: Box::new(after),
            });
        }
    }

    /// The zones were renumbered by a removal: the steps that edited zones are forgotten.
    pub(super) fn drop_zone_history(&mut self) {
        self.flush_undo_drag();
        self.undo.drop_zone_steps();
    }

    /// Puts a zone's settings back (or forward) as the history says: the zone is found by its
    /// persistent id, and a zone that is gone leaves the step without effect.
    pub(super) fn apply_zone_history(
        &mut self,
        id: Option<u32>,
        settings: bibites_core::settings::ZoneSettings,
    ) {
        let zones = self.zone_settings_list();
        let Some(index) = zones.iter().position(|zone| zone.zone_id == id) else {
            return;
        };
        let Some(zone) = self.world.zones.zone_id_at(index) else {
            return;
        };
        match self.world.apply_zone_settings(zone, settings) {
            Ok(()) => self.refresh_overlay(0.0),
            Err(error) => self.last_action = format!("zone history rejected: {error}"),
        }
    }

    /// Ctrl + Z / Ctrl + Shift + Z (`UINavigationManager.Update`): only with something open on the
    /// Escape stack, exactly like the game (`emptyEscapeStack` returns first).
    pub(super) fn undo_or_redo(&mut self, redo: bool) {
        if self.panels.is_empty() {
            return;
        }
        self.flush_undo_drag();
        let target = if redo {
            self.undo.redo()
        } else {
            self.undo.revert()
        };
        match target {
            Some(UndoAction::Settings(pair)) => {
                let settings = if redo { pair.1 } else { pair.0 };
                match self.world.apply_settings(settings) {
                    Ok(()) => {
                        self.last_action = if redo { "redo" } else { "undo" }.to_owned();
                    }
                    Err(error) => self.last_action = format!("undo failed: {error}"),
                }
            }
            Some(UndoAction::Zone { id, before, after }) => {
                self.apply_zone_history(id, if redo { *after } else { *before });
                self.last_action = if redo { "redo" } else { "undo" }.to_owned();
            }
            None => {}
        }
    }

    /// Flips a toggle of the dynamic panel.
    pub(super) fn dyn_toggle(&mut self, index: usize) {
        if self.setting_is_animated(index) {
            return;
        }
        let label = crate::setting_ui_data::SETTING_UI
            .get(index)
            .map_or("setting", |row| row.name);
        self.dyn_edit(label, |settings| {
            crate::dyn_panel::toggle_value(settings, index)
        });
    }

    /// Resets dynamic-panel settings to their defaults.
    pub(super) fn dyn_reset(&mut self, indices: &[usize]) {
        let indices: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|index| !self.setting_is_animated(*index))
            .collect();
        let indices = &indices[..];
        let tps = self.tps_defaults;
        self.dyn_edit("settings", |settings| {
            crate::dyn_panel::reset_values(settings, indices, tps)
        });
    }

    /// Moves a dynamic-panel slider to the cursor (`x` in screen px).
    pub fn dyn_slide(&mut self, index: usize, track: (f32, f32), cursor_x: f32) {
        if self.setting_is_animated(index) {
            return;
        }
        let label = crate::setting_ui_data::SETTING_UI
            .get(index)
            .map_or("setting", |row| row.name);
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        let tps = self.tps_defaults;
        self.dyn_edit(label, |settings| {
            crate::dyn_panel::slide_value(settings, index, track, x, tps)
        });
    }

    /// `Slider.OnPointerDown` for the time-speed slider: how far from its handle's middle (reference px) a press at screen `cursor_x` is, when it is
    /// on the handle (the handle then keeps its place and the speed does not jump), `None` on the track (the handle goes under the pointer).
    #[must_use]
    pub fn speed_slider_grab(&self, track: (f32, f32), cursor_x: f32) -> Option<f32> {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let handle = track.0 + Self::speed_fraction(self.speed) * (track.1 - track.0);
        crate::menu::slider_grab_on(handle, cursor_x / scale, 1.0)
    }

    /// The same for the slider of setting row `index` (a dynamic settings panel row): the handle is at the setting's value.
    #[must_use]
    pub fn dyn_slider_grab(&self, index: usize, track: (f32, f32), cursor_x: f32) -> Option<f32> {
        let row = crate::setting_ui_data::SETTING_UI.get(index)?;
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let (mode, _) = crate::dyn_panel::slider_info_or_default(row);
        let default = crate::dyn_panel::default_of(row, self.tps_defaults);
        let value = crate::dyn_panel::read_value(&self.world.settings, row);
        let handle = track.0
            + crate::dyn_panel::fraction_of(mode, row, default, value) * (track.1 - track.0);
        crate::menu::slider_grab_on(handle, cursor_x / scale, 1.0)
    }

    /// A press has taken a slider at screen `cursor_x`: `grab` is [`Self::speed_slider_grab`] / [`Self::dyn_slider_grab`]'s answer. On the handle
    /// the slider keeps the offset and waits for the pointer to move; on the track it follows the pointer from the first call.
    pub fn begin_slider_hold(&mut self, grab: Option<f32>, cursor_x: f32) {
        self.slider_grab = grab.unwrap_or(0.0);
        self.slider_press_x = grab.map(|_| cursor_x);
    }

    /// Whether the held slider is to follow the pointer at screen `cursor_x`: not while a press on its handle has not moved yet.
    pub(super) fn slider_moved(&mut self, cursor_x: f32) -> bool {
        crate::menu::slider_follow(&mut self.slider_press_x, cursor_x)
    }

    /// Where the held slider's handle goes (reference px on the track's axis) for the pointer at screen `cursor_x`: the pointer less the offset
    /// the press took, `None` while a press on the handle has not moved. Every held slider of the game reads its value from this.
    pub(crate) fn slider_x(&mut self, cursor_x: f32) -> Option<f32> {
        let (scale, shift) = self.slider_canvas();
        self.slider_moved(cursor_x)
            .then_some(cursor_x / scale - shift - self.slider_grab)
    }

    /// The scale and the horizontal move (reference px) the sliders' tracks are at: the UI's own, or the Bibite Editor's anchor while it is open (it
    /// covers the screen, so no other panel's slider is held then).
    fn slider_canvas(&self) -> (f32, f32) {
        let (width, height) = (self.camera.screen.x, self.camera.screen.y);
        if self.bibite_editor.is_some() {
            let place = crate::template_editor_ui::place(width, height);
            (place.s, place.shift.x)
        } else {
            (crate::ui::UiFrame::scaler(width, height), 0.0)
        }
    }

    /// A press at screen `cursor_x` takes a slider whose handle sits at `fraction` of `track` (reference px; `None`: no handle to take): the
    /// press holds it by the handle or, on the track, moves the handle under the pointer.
    pub fn press_slider(&mut self, fraction: Option<f32>, track: (f32, f32), cursor_x: f32) {
        let (scale, shift) = self.slider_canvas();
        let grab = fraction.and_then(|fraction| {
            crate::menu::slider_grab_at(fraction, track, cursor_x / scale - shift)
        });
        self.begin_slider_hold(grab, cursor_x);
    }

    /// Whether a settings animator animates the setting of row `index`: it cannot be edited by hand meanwhile (`SetInteractable(false)`).
    #[must_use]
    pub fn setting_is_animated(&self, index: usize) -> bool {
        crate::setting_ui_data::SETTING_UI
            .get(index)
            .is_some_and(|row| self.world.is_animated(row.field))
    }

    /// Flips a boolean scenario setting (dynamic-settings checkbox).
    pub(super) fn toggle_scenario_setting(&mut self, index: usize) {
        use bibites_core::settings::{ScenarioSettings, SettingValue};
        let Some(meta) = ScenarioSettings::SETTINGS.get(index) else {
            return;
        };
        let Some(SettingValue::Bool(current)) = self.world.settings.scenario.get_by_key(meta.key)
        else {
            return;
        };
        let mut settings = self.world.settings.clone();
        if settings
            .scenario
            .set_by_key(meta.key, SettingValue::Bool(!current))
            .is_none()
        {
            return;
        }
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.last_action = format!("{} = {}", meta.label, !current);
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("setting rejected: {error}"),
        }
    }

    /// Local achievement progress `(name, achieved, progress text)`.
    #[must_use]
    pub fn achievement_progress(&self) -> Vec<(String, bool, String)> {
        let days = self.world.simulated_time() / 86_400.0;
        let population = self.hud.population;
        let generation = self.hud.generation_mean;
        vec![
            (
                "Bibite 100 children".to_owned(),
                population >= 100,
                format!("population {population}/100"),
            ),
            (
                "Bibite 1 day old".to_owned(),
                self.hud.age_mean_hours >= 24.0,
                format!("mean age {:.1}/24 h", self.hud.age_mean_hours),
            ),
            (
                "Bibite Editor 100".to_owned(),
                self.editor_genome.is_some(),
                "open the genome editor".to_owned(),
            ),
            (
                "Bibite Einstein".to_owned(),
                generation >= 10.0,
                format!("gen {generation:.1}/10"),
            ),
            (
                "Simulation 1 FPS".to_owned(),
                self.fps <= 1 && self.fps > 0,
                format!("fps {}", self.fps),
            ),
            (
                "Simulation 7 days".to_owned(),
                days >= 7.0,
                format!("{days:.2}/7 days"),
            ),
            (
                "User snapshot".to_owned(),
                self.save_entries
                    .iter()
                    .any(|entry| entry.name.contains("viewer")),
                "save a world".to_owned(),
            ),
        ]
    }

    /// Refreshes challenge/champion candidates and opens the picker.
    pub fn open_challenge_picker(&mut self) {
        let _ = self.storage.ensure_layout();
        let all_scenarios: Vec<(String, PathBuf)> =
            bibites_io::storage::list_scenarios(&self.storage)
                .map(|entries| {
                    entries
                        .into_iter()
                        .map(|entry| (entry.name, entry.path))
                        .collect()
                })
                .unwrap_or_default();
        // `ScenarioSelectorPanel` lists challenges separately: only scenarios that define
        // a challenge. Without any, fall back to every scenario so a custom challenge can
        // still be started locally.
        let challenge_only: Vec<(String, PathBuf)> = all_scenarios
            .iter()
            .filter(|(_, path)| {
                bibites_io::load_scenario_bundle(path)
                    .is_ok_and(|bundle| bundle.settings_file.challenge.is_some())
            })
            .cloned()
            .collect();
        self.challenge_scenarios = if challenge_only.is_empty() {
            all_scenarios
        } else {
            challenge_only
        };
        self.champion_templates = bibites_io::storage::list_template_entries(&self.storage)
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| (entry.name, entry.path))
                    .collect()
            })
            .unwrap_or_default();
        self.challenge_scenario_selected = self
            .challenge_scenario_selected
            .min(self.challenge_scenarios.len().saturating_sub(1));
        self.champion_selected = self
            .champion_selected
            .min(self.champion_templates.len().saturating_sub(1));
        if self.challenge_draft.is_none() {
            self.challenge_draft = Some(
                self.challenge_params
                    .clone()
                    .unwrap_or_else(bibites_core::settings::ChallengeParameters::game_defaults),
            );
        }
        self.panels.open(crate::ui::PanelKind::ChallengePicker);
        self.last_action = format!(
            "{} challenge(s), {} champion template(s)",
            self.challenge_scenarios.len(),
            self.champion_templates.len()
        );
    }

    /// Rebuilds the draft parameters from the selected timer/star presets.
    pub(super) fn rebuild_challenge_draft(&mut self) {
        use bibites_core::settings::{
            ChallengeParameters, Comparator, ConditionGroup, SimCondition, SimMetric,
        };
        const TIMERS: [&str; 6] = ["300", "600", "1200", "1800", "3600", "7200"];
        const STARS: [&str; 6] = ["10", "25", "50", "100", "200", "400"];
        let tag_condition = |value: &'static str| {
            ConditionGroup::single(SimCondition::new(
                SimMetric::TagCount,
                "Champion",
                Comparator::GreaterThanOrEqual,
                SimMetric::Constant,
                value,
            ))
        };
        let mut params = ChallengeParameters::game_defaults();
        params.exit_condition = ConditionGroup::single(SimCondition::new(
            SimMetric::Time,
            "",
            Comparator::GreaterThanOrEqual,
            SimMetric::Constant,
            TIMERS[self.challenge_timer_index.min(TIMERS.len() - 1)],
        ));
        params.one_star_condition = tag_condition(STARS[self.challenge_star_indices[0].min(5)]);
        params.two_star_condition = tag_condition(STARS[self.challenge_star_indices[1].min(5)]);
        params.three_star_condition = tag_condition(STARS[self.challenge_star_indices[2].min(5)]);
        self.challenge_draft = Some(params);
    }

    /// Adjusts timer/stars in the challenge parameters panel.
    pub fn adjust_challenge_param(&mut self, index: usize, delta: i32) {
        match index {
            0 => {
                self.challenge_timer_index =
                    (self.challenge_timer_index as i32 + delta).clamp(0, 5) as usize;
            }
            star @ 1..=3 => {
                let slot = star - 1;
                self.challenge_star_indices[slot] =
                    (self.challenge_star_indices[slot] as i32 + delta).clamp(0, 5) as usize;
            }
            _ => return,
        }
        self.rebuild_challenge_draft();
        self.last_action = "challenge parameters updated".to_owned();
    }

    /// Persists draft challenge parameters into the source scenario.
    pub fn save_challenge_params(&mut self) {
        let Some(path) = self.source_scenario.clone() else {
            self.last_action = "challenge save: no source scenario".to_owned();
            return;
        };
        let Some(draft) = self.challenge_draft.clone() else {
            return;
        };
        let result = (|| {
            let mut bundle =
                bibites_io::load_scenario_bundle(&path).map_err(|error| error.to_string())?;
            bundle.settings_file.challenge = Some(draft);
            bibites_io::storage::update_scenario_settings(&path, &bundle.settings_file)
                .map_err(|error| error.to_string())
        })();
        match result {
            Ok(()) => self.last_action = format!("challenge saved {}", path.display()),
            Err(error) => self.last_action = format!("challenge save failed: {error}"),
        }
    }

    /// Puts a freshly built world in the place of the running one (what loading a scenario or a save does to the app).
    pub(crate) fn adopt_world(&mut self, loaded: LoadedWorld) {
        self.world = loaded.world;
        self.undo.clear();
        self.undo_drag = None;
        self.tail_states = initial_tail_states(&self.world);
        self.selected = None;
        self.selected_egg = None;
        self.selection = None;
        self.follow_selected = false;
        self.multi = None;
        self.selected_tool = None;
        self.tool_panel_open = false;
        self.tool_drag = None;
        self.placer = None;
        self.template_pick = None;
        self.placer_pause = None;
        self.forget_zone_editor();
        self.accumulator = 0.0;
        self.sim_ticks = 0;
        self.fit_bibites();
    }

    /// Starts the local scored challenge (game-default parameters, local only).
    pub fn start_local_challenge(&mut self) {
        use bibites_core::settings::ChallengeParameters;
        // A challenge scenario with a champion picked: the game's own start (`StartChallenge(true)`).
        if let (Some((_, scenario)), Some((champion_name, champion_path))) = (
            self.challenge_scenarios
                .get(self.challenge_scenario_selected)
                .cloned(),
            self.champion_templates.get(self.champion_selected).cloned(),
        ) {
            let start = crate::challenge_run::ChallengeStart {
                scenario,
                champion: Some(crate::challenge_run::Champion {
                    path: champion_path,
                    name: champion_name,
                }),
                as_challenge: true,
            };
            let seed = self.world.seed ^ 0x5EED_C0DE;
            if let Ok((loaded, Some(setup))) =
                LoadedWorld::load_challenge_start(&start, seed, self.world.threads())
            {
                self.adopt_world(loaded);
                self.begin_challenge(setup);
                self.last_action = "challenge started".to_owned();
                return;
            }
        }
        let mut parameters = self
            .challenge_draft
            .clone()
            .or_else(|| self.challenge_params.clone())
            .unwrap_or_else(ChallengeParameters::game_defaults);
        // `ChallengeManager` / `ScenarioSelectorPanel.StartChallenge`: a challenge runs in
        // a *fresh* world built from its scenario (so the `Time` metric starts at 0 and
        // pre-existing "Champion" tags cannot count). Fall back to the running world only
        // when the scenario cannot be loaded.
        if let Some((_, path)) = self
            .challenge_scenarios
            .get(self.challenge_scenario_selected)
            .cloned()
        {
            // The challenge definition (exit condition, scoring, star conditions) is part
            // of the scenario file; the local draft only applies to scenarios without one.
            if let Some(embedded) = bibites_io::load_scenario_bundle(&path)
                .ok()
                .and_then(|bundle| bundle.settings_file.challenge.clone())
            {
                parameters = embedded;
            }
            match LoadedWorld::load(Some(&path), 12_345, 1, self.world.threads()) {
                Ok(loaded) => {
                    self.world = loaded.world;
                    self.undo.clear();
                    self.undo_drag = None;
                    self.tail_states = initial_tail_states(&self.world);
                    self.selected = None;
                    self.selected_egg = None;
                    self.selection = None;
                    self.follow_selected = false;
                    self.multi = None;
                    self.selected_tool = None;
                    self.tool_panel_open = false;
                    self.tool_drag = None;
                    self.placer = None;
                    self.template_pick = None;
                    self.placer_pause = None;
                    self.forget_zone_editor();
                    self.accumulator = 0.0;
                    self.sim_ticks = 0;
                    self.fit_bibites();
                }
                Err(error) => {
                    self.last_action = format!("challenge scenario not loaded: {error}");
                }
            }
        }
        let started = self.world.simulated_time();
        let scenario_name = self
            .challenge_scenarios
            .get(self.challenge_scenario_selected)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "Local Challenge".to_owned());
        let champion_name = self
            .champion_templates
            .get(self.champion_selected)
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        let champion_path = self
            .champion_templates
            .get(self.champion_selected)
            .map(|(_, path)| path.display().to_string())
            .unwrap_or_default();
        self.challenge_high = self.challenge.as_ref().map(|session| session.score_info());
        // Insert the champion spawn row, then spawn the champion immediately so
        // the challenge starts with it on the field.
        if let Some((_, champion_path)) =
            self.champion_templates.get(self.champion_selected).cloned()
        {
            parameters.champion.path = champion_path.display().to_string();
            parameters.champion.is_external = true;
            parameters.champion.tagging = bibites_core::settings::Tagging::CustomTagging;
            parameters.champion.tag = "Champion".to_owned();
            // The spawn row is what spawns the champions: `minimum` of them at the spawner's next pass (the game's rows do the
            // same; spawning one more at the camera was this port's own addition).
            if let Err(error) = self.world.add_bibite_spawn(parameters.champion.clone()) {
                self.last_action = format!("champion spawn row rejected: {error}");
            }
        } else if !parameters.champion.path.is_empty() {
            // Scenario-embedded challenge champion row (no picker override).
            if let Err(error) = self.world.add_bibite_spawn(parameters.champion.clone()) {
                self.last_action = format!("champion spawn row rejected: {error}");
            } else {
                self.last_action = "champion spawned".to_owned();
            }
        }
        self.challenge = Some(bibites_core::world::ChallengeSession::new(
            parameters,
            scenario_name,
            "Survive and grow the Champion line (local score)",
            champion_name,
            champion_path,
            started,
        ));
        self.challenge_end_shown = false;
        self.challenge_record = None;
        self.last_action = "challenge started".to_owned();
    }

    /// Advances the challenge session; called once per viewer frame after ticks.
    pub fn update_challenge(&mut self, sim_dt: f32) {
        let Some(session) = self.challenge.as_mut() else {
            return;
        };
        if session.tick(&self.world, sim_dt) {
            let info = session.score_info();
            let high_is_better = session.parameters.high_score_is_better;
            self.challenge_high = Some(info.clone());
            self.challenge_record = match bibites_io::storage::record_challenge_result_over(
                &self.storage,
                &info,
                high_is_better,
                &utc_iso8601(),
                Some(bibites_io::prefs::GamePrefs::global()),
            ) {
                Ok(outcome) => Some(outcome),
                Err(error) => {
                    self.last_action = format!("could not store challenge result: {error}");
                    None
                }
            };
            self.challenge_stars_achievements(&info.challenge_name, info.star_attained);
            self.challenge_end_shown = true;
            // `ChallengeManager.RunChallenge` pauses the game ("ChallengeEnd")
            // before showing the end popup (cs:84-85); `ContinueAsScenario` gives that pause back.
            self.challenge_end_pause = Some(self.paused);
            self.paused = true;
            self.last_action = "challenge ended".to_owned();
        }
    }

    /// Current challenge status line for HUD/tests.
    #[cfg(test)]
    #[must_use]
    pub fn challenge_status(&self) -> Option<(u32, u8, f64, bool)> {
        let session = self.challenge.as_ref()?;
        Some((
            session.stars as u32,
            session.stars,
            session.elapsed_s,
            session.state == bibites_core::world::ChallengeState::Ended,
        ))
    }

    /// Hotkey action names in display order (prefs default keys).
    #[must_use]
    pub fn hotkey_actions() -> [&'static str; 8] {
        [
            "pause",
            "step",
            "fit",
            "fit_bibites",
            "reset_view",
            "toggle_grid",
            "toggle_pheromones",
            "screenshot",
        ]
    }

    /// Assigns a captured key string to a hotkey action (UserPreferences).
    pub fn assign_hotkey(&mut self, index: usize, key: &str) {
        let actions = Self::hotkey_actions();
        let Some(action) = actions.get(index) else {
            return;
        };
        self.prefs
            .hotkeys
            .insert((*action).to_owned(), key.to_owned());
        self.hotkey_listening = None;
        if let Err(error) = bibites_io::storage::save_user_preferences(&self.storage, &self.prefs) {
            self.last_action = format!("hotkey save failed: {error}");
        } else {
            self.last_action = format!("hotkey {action} = {key}");
        }
    }

    /// Resets hotkeys to the game defaults (UserPreferences).
    pub fn reset_hotkeys(&mut self) {
        self.prefs.hotkeys = bibites_io::storage::default_hotkeys();
        if let Err(error) = bibites_io::storage::save_user_preferences(&self.storage, &self.prefs) {
            self.last_action = format!("hotkey reset failed: {error}");
        } else {
            self.last_action = "hotkeys reset".to_owned();
        }
    }

    /// Renames the selected local Workshop item to the draft name.
    pub fn rename_workshop_selected(&mut self) {
        let Some((_name, path, _kind)) = self.workshop.get(self.workshop_selected).cloned() else {
            self.last_action = "workshop rename: no selection".to_owned();
            return;
        };
        let name = self.workshop_name_draft.trim().to_owned();
        if name.is_empty() {
            self.last_action = "workshop rename: empty name".to_owned();
            return;
        }
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.rename_workshop(&path, &name) {
            Ok(_) => {
                self.refresh_workshop();
                self.last_action = format!("renamed workshop item to {name}");
            }
            Err(error) => self.last_action = format!("workshop rename failed: {error}"),
        }
    }

    /// Refreshes the local Workshop browser entries.
    pub fn refresh_workshop(&mut self) {
        self.workshop.clear();
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("workshop layout failed: {error}");
            return;
        }
        match bibites_io::storage::list_workshop_entries(&self.storage) {
            Ok(entries) => {
                self.workshop = entries
                    .into_iter()
                    .map(|entry| (entry.name, entry.path, entry.kind))
                    .collect();
                self.workshop_selected = self
                    .workshop_selected
                    .min(self.workshop.len().saturating_sub(1));
                self.last_action = format!("{} workshop item(s)", self.workshop.len());
            }
            Err(error) => self.last_action = format!("workshop list failed: {error}"),
        }
    }

    /// Exports the selected Workshop entry into `target/workshop-export/`.
    pub fn export_workshop_selected(&mut self) {
        let Some((name, path, _kind)) = self.workshop.get(self.workshop_selected).cloned() else {
            self.last_action = "workshop export: no selection".to_owned();
            return;
        };
        let dest_dir = Path::new("target").join("workshop-export");
        if let Err(error) = std::fs::create_dir_all(&dest_dir) {
            self.last_action = format!("export failed: {error}");
            return;
        }
        let dest = dest_dir.join(&name);
        match bibites_io::storage::export_workshop_item(&path, &dest) {
            Ok(()) => self.last_action = format!("exported {}", dest.display()),
            Err(error) => self.last_action = format!("export failed: {error}"),
        }
    }

    /// Deletes the selected Workshop entry.
    pub fn delete_workshop_selected(&mut self) {
        let Some((name, path, _kind)) = self.workshop.get(self.workshop_selected).cloned() else {
            self.last_action = "workshop delete: no selection".to_owned();
            return;
        };
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.delete_workshop(&path) {
            Ok(_rows) => {
                self.refresh_workshop();
                self.last_action = format!("deleted workshop item {name}");
            }
            Err(error) => self.last_action = format!("delete failed: {error}"),
        }
    }

    /// Applies viewer preferences to live scene state.
    pub fn apply_user_preferences(&mut self) {
        self.scene_options.grid = self.prefs.show_grid;
        self.scene_options.pheromones = self.prefs.show_pheromones;
        if let Err(error) = bibites_io::storage::save_user_preferences(&self.storage, &self.prefs) {
            self.last_action = format!("prefs save failed: {error}");
        } else {
            self.last_action = "preferences applied".to_owned();
        }
    }

    /// Maps a captured settings control to a viewer preference.
    pub fn set_pref_by_key(&mut self, key: &str, value: crate::ui::ControlValue) -> bool {
        use crate::ui::ControlValue;
        let flag = match value {
            ControlValue::Flag(flag) => Some(flag),
            ControlValue::Choice(choice) => Some(choice != 0),
            _ => None,
        };
        let number = match value {
            ControlValue::Float(float) => Some(float),
            ControlValue::Integer(int) => Some(int as f32),
            ControlValue::Choice(choice) => Some(choice as f32),
            _ => None,
        };
        let applied = if key.contains("fullscreen") {
            if let Some(flag) = flag {
                self.prefs.fullscreen = flag;
            }
            true
        } else if key.contains("resolution") || key.contains("screen size") {
            if let Some(choice) = number {
                let presets = [
                    (1280, 720),
                    (1600, 900),
                    (1920, 1080),
                    (2560, 1440),
                    (3840, 2160),
                ];
                let (width, height) = presets[(choice as usize).min(presets.len() - 1)];
                self.prefs.resolution_width = width;
                self.prefs.resolution_height = height;
            }
            true
        } else if key.contains("ui scale") || key.contains("uiscale") {
            if let Some(number) = number {
                self.prefs.ui_scale = number.clamp(0.5, 3.0);
            }
            true
        } else if key.contains("pheromone") && !key.contains("production") {
            if let Some(flag) = flag {
                self.prefs.show_pheromones = flag;
                self.scene_options.pheromones = flag;
            } else if let Some(number) = number {
                self.prefs.pheromone_opacity = number.clamp(0.0, 1.0);
            }
            true
        } else if key.contains("background") {
            self.prefs.background_mode = format!("{value:?}");
            true
        } else if key.contains("grid") {
            if let Some(flag) = flag {
                self.prefs.show_grid = flag;
                self.scene_options.grid = flag;
            }
            true
        } else if key.contains("node name") {
            if let Some(flag) = flag {
                self.prefs.show_node_names = flag;
            }
            true
        } else if key.contains("autosave") && key.contains("period") {
            if let Some(number) = number {
                self.prefs.autosave_period_minutes = number.max(0.0) as u32;
            }
            true
        } else if key.contains("max") && key.contains("save") {
            if let Some(number) = number {
                self.prefs.autosave_max_files = number.max(0.0) as u32;
            }
            true
        } else if key.contains("pause after") {
            if let Some(flag) = flag {
                self.prefs.pause_after_load = flag;
            }
            true
        } else if key.contains("reload after") {
            if let Some(flag) = flag {
                self.prefs.reload_after_autosaves = flag;
            }
            true
        } else if key.contains("minimum fps") || key.contains("min fps") {
            if let Some(number) = number {
                self.prefs.min_fps = number.max(0.0) as u32;
            }
            true
        } else if key.contains("selection") {
            if let Some(flag) = flag {
                self.prefs.selection_outline = flag;
            }
            true
        } else if key.contains("camera") {
            if let Some(number) = number {
                self.prefs.camera_pan_speed = number.max(0.1);
            }
            true
        } else {
            false
        };
        if applied {
            self.last_action = format!("pref {key}");
        }
        applied
    }

    /// `BibiteStatsPanel.EditBibite`: `new BibiteTemplate(body)` (named after its species, or its tag, with its genes and its brain),
    /// then `BibiteTemplateSelectorPanel.OpenForBibiteEditor`: the Library opens and the Bibite Editor on the template over it.
    pub fn open_template_editor_for_selection(&mut self) {
        let Some(id) = self.selected else {
            return;
        };
        let Some(record) = self.world.bibites.get(id) else {
            return;
        };
        let name = record
            .meta
            .species
            .and_then(|species| self.world.species.get(species))
            .map(|species| species.name())
            .or_else(|| record.meta.species_tag.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| crate::template_editor::DEFAULT_NAME.to_owned());
        let model = self.make_template_editor(
            record.genome.genes,
            name,
            String::new(),
            record.brain.clone(),
        );
        self.open_library_for_editor(model);
    }

    /// `SpeciesPanel.EditBibite`: `new BibiteTemplate(selectedSpecies.template)` (named after the species, with its genes and its
    /// brain) in the Bibite Editor over the Library.
    pub fn species_edit(&mut self) {
        let Some(id) = self.species_info else {
            return;
        };
        let Some(record) = self.world.species.get(id) else {
            return;
        };
        let model = self.make_template_editor(
            record.template.genome.genes,
            record.name(),
            String::new(),
            record.template.brain.clone(),
        );
        self.open_library_for_editor(model);
    }

    /// A model for the Bibite Editor on a template's parts, with the player's template folder behind its name check.
    #[must_use]
    pub fn make_template_editor(
        &self,
        genes: [f32; bibites_core::genome::N_GENES],
        name: String,
        description: String,
        brain: Brain,
    ) -> crate::template_editor::TemplateEditor {
        let folder = self.storage.templates_dir();
        let official = crate::template_editor::official_names(&folder);
        crate::template_editor::TemplateEditor::from_parts(
            genes,
            name,
            description,
            brain,
            std::collections::BTreeMap::new(),
            official,
            move |name| folder.join(format!("{name}.bb8template")).is_file(),
        )
    }

    /// `BibiteTemplateSelectorPanel.OpenForBibiteEditor(template)`: the Library opens (it pauses the game while it is open) and the
    /// editor opens on the template over it, with "Save and submit" (`AfterEditorSubmit`).
    pub fn open_library_for_editor(&mut self, model: crate::template_editor::TemplateEditor) {
        self.sync_escape_stack();
        self.panels.open_once(crate::ui::PanelKind::Library);
        self.open_template_editor(model, true);
    }

    /// The Library's buttons `EditSelectedBibite` (the selected template or saved bibite, `path`) and `OpenEditorForNewBibite`
    /// (`path` is `None`: `EditTemplate(null)`). `submit` is whether the editor has "Save and submit".
    pub fn open_editor_from_library(&mut self, path: Option<&Path>, submit: bool) {
        let folder = self.storage.templates_dir();
        let official = crate::template_editor::official_names(&folder);
        let exists = move |name: &str| folder.join(format!("{name}.bb8template")).is_file();
        let model = match path {
            Some(path) => {
                match crate::template_editor::TemplateEditor::from_file(path, official, exists) {
                    Ok(model) => model,
                    Err(error) => {
                        self.last_action = format!("could not read {}: {error}", path.display());
                        return;
                    }
                }
            }
            None => crate::template_editor::TemplateEditor::new_empty(
                crate::template_editor::blank_brain(),
                official,
                exists,
            ),
        };
        self.open_template_editor(model, submit);
    }

    /// `BibiteEditorPanel.EditTemplate`: the editor shows over everything, on its Genes tab. `submit` is whether it has the
    /// "Save and submit" button (`actionOnSubmit != null`).
    pub fn open_template_editor(
        &mut self,
        model: crate::template_editor::TemplateEditor,
        submit: bool,
    ) {
        self.value_edit = None;
        self.library_refill = None;
        // `BibiteBrainEditor.FillEditor`: the brain editor takes the template's nodes, connections and kept positions, and sizes its
        // canvas by the window.
        let mut session = crate::template_editor_ui::EditorSession::for_screen(
            model,
            [self.camera.screen.x, self.camera.screen.y],
        );
        session.submit = submit;
        self.bibite_editor = Some(session);
        // The target's and the inspector's Escape entries come first, so the editor is the newest (`UINavigationManager`).
        self.sync_escape_stack();
        self.panels.open_once(crate::ui::PanelKind::BibiteEditor);
        self.last_action = "Bibite Editor opened".to_owned();
    }

    /// `BibiteEditorPanel.ClosePanel`: the Library under it fills its lists again (`AfterEditorClose`).
    pub fn close_template_editor(&mut self) {
        self.bibite_editor = None;
        self.value_edit = None;
        self.panels.close(crate::ui::PanelKind::BibiteEditor);
        self.library_refill = Some(None);
    }

    /// A control of the Bibite Editor was clicked.
    pub fn apply_editor_action(&mut self, action: crate::template_editor_ui::EditorAction) {
        use crate::template_editor_ui::{EditorAction, max_scroll_rows, visible_rows};
        let (width, height) = (self.camera.screen.x, self.camera.screen.y);
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        match action {
            EditorAction::Tab(tab) => {
                session.view.tab = tab;
                session.view.focus = None;
            }
            EditorAction::Save => self.editor_save(false),
            EditorAction::Submit => self.editor_save(true),
            EditorAction::Back => self.close_template_editor(),
            // `BibiteEditorPreview.ToggleOpenPreview`.
            EditorAction::Info => {
                session.view.info_open = !session.view.info_open;
                session.view.focus = None;
            }
            // `SpriteGenerator.SaveSpriteOfPreview` asks for a file with the system's save dialog and builds the picture from the
            // previewer's sprites: neither is available here.
            EditorAction::SaveSprite => self.editor_save_sprite(),
            // A slider follows the cursor while it is held (`editor_gene_slide`).
            EditorAction::GeneSlide(..) => {}
            EditorAction::GeneReset(gene) => {
                let gene = usize::from(gene).min(bibites_core::genome::N_GENES - 1);
                session.model.reset_gene(gene);
            }
            EditorAction::Focus(field) => {
                session.view.focus = Some(field);
                session.view.idle = 0.0;
                // The keyboard is the field's now: the Brain tab's label and filter fields let go of it.
                session.view.brain.label_focus = false;
                session.view.brain.filter_focus = false;
            }
            EditorAction::Page(up) => {
                let rows = &mut session.view.scroll_rows;
                let (page, max) = (visible_rows(width, height), max_scroll_rows(width, height));
                *rows = if up {
                    (*rows).min(max).saturating_sub(page)
                } else {
                    (*rows + page).min(max)
                };
            }
            EditorAction::Brain(action) => self.editor_brain_action(action),
        }
    }

    /// `SaveSpriteOfBibite`: the previewer's sprites on one sheet (see `sprite_export.rs`), as `bibite_<time>.png` in the data folder (the game asks with the
    /// system's save dialog).
    pub(super) fn editor_save_sprite(&mut self) {
        let Some(session) = self.bibite_editor.as_ref() else {
            return;
        };
        let Some(assets) = self.assets.as_ref() else {
            if let Some(session) = self.bibite_editor.as_mut() {
                session.view.status = "The sprites of the bibite are not available".to_owned();
            }
            return;
        };
        let genome = session.model.genome();
        let size = crate::preview::editor_size(&genome, self.procedural_size);
        let numbers = crate::preview::scale_of(
            assets,
            &genome,
            size,
            &crate::preview::EDITOR,
            crate::preview::ProceduralSize::Both,
        );
        // `SpriteGeneratorSettings.ImageRatio` and `SpriteGeneratorSavePath` are read from the settings file at each save.
        let mut settings =
            crate::user_settings::UserSettings::load(self.user_settings_path.clone());
        let ratio = settings.sprite_pixel_ratio();
        let Some(bytes) = crate::sprite_export::png(assets, &genome, numbers.size_index, ratio)
        else {
            if let Some(session) = self.bibite_editor.as_mut() {
                session.view.status = "The sprites of the bibite are not available".to_owned();
            }
            return;
        };
        let folder = settings
            .sprite_save_folder()
            .filter(|folder| folder.is_dir())
            .unwrap_or_else(|| self.storage.root.clone());
        let path = folder.join(format!(
            "bibite_{}.png",
            crate::menu::file_stamp(std::time::SystemTime::now())
        ));
        let status = match std::fs::write(&path, bytes) {
            Ok(()) => {
                // `SpriteGeneratorSavePath.SetValue`: the next sprite starts in the same folder.
                settings.set_sprite_save_folder(&folder);
                format!("Saved {}", path.display())
            }
            Err(error) => format!("System.IO: {error}"),
        };
        self.last_action.clone_from(&status);
        if let Some(session) = self.bibite_editor.as_mut() {
            session.view.status = status;
        }
    }

    /// `SaveAndContinue` / `SaveAndSubmit`: the template goes to the templates folder; a submit closes the editor.
    pub(super) fn editor_save(&mut self, close: bool) {
        let folder = self.storage.templates_dir();
        let pretty = self.format_bibite_json;
        // The buttons work while the name and the brain are valid (`UpdateValidity`).
        if !self
            .bibite_editor
            .as_ref()
            .is_some_and(crate::template_editor_ui::EditorSession::can_save)
        {
            return;
        }
        // `SaveTemplate`: `brainEditor.PrepareForTemplateSave()` first, then the template takes its nodes, connections and positions.
        if let Err(error) = self.editor_brain_into_template() {
            self.last_action = format!("could not save the template: {error}");
            if let Some(session) = self.bibite_editor.as_mut() {
                session.view.status = format!("Could not save: {error}");
            }
            return;
        }
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        // `anyChange || brainEditor.anyChange` (the brain's was handed to the model above).
        let changed = session.model.any_change;
        match session.model.save(&folder, pretty) {
            Ok((path, _source)) => {
                session.view.status = format!("Saved {}", path.display());
                self.last_action = format!("saved {}", path.display());
                if changed {
                    self.editor_saved_achievements();
                }
                let Some(session) = self.bibite_editor.as_mut() else {
                    return;
                };
                if close && session.submit {
                    // `submitAction(SaveTemplate())` is `AfterEditorSubmit`: the Library fills its lists again and selects the
                    // template that was saved; `ClosePanel` then finds no close listener left.
                    let name = session.model.name().to_owned();
                    self.close_template_editor();
                    self.library_refill = Some(Some(name));
                }
            }
            Err(error) => {
                session.view.status = format!("Could not save: {error}");
                self.last_action = format!("could not save the template: {error}");
            }
        }
    }

    /// The picture of the editor's template: its procedural bibite, `size` canvas units across, rendered at `pixels_per_unit` screen
    /// pixels per unit; `None` without the game's sprites.
    #[must_use]
    pub fn editor_picture(
        &self,
        size: [f32; 2],
        pixels_per_unit: f32,
    ) -> Option<std::sync::Arc<crate::ui::UiTexture>> {
        let assets = self.assets.as_ref()?;
        let session = self.bibite_editor.as_ref()?;
        let genome = session.model.genome();
        // `ProceduralGenePreviewer.UpdatePreview`: its own size, and the sprite tier is always the one closest to it.
        let request = crate::preview::PreviewRequest {
            genome: &genome,
            size: Some(crate::preview::editor_size(&genome, self.procedural_size)),
            style: crate::preview::EDITOR,
            procedural: crate::preview::ProceduralSize::Both,
            picture: size,
            pixels_per_unit,
        };
        self.previews.get(assets, &request)
    }

    /// A gene slider of the editor was pressed on its track (`gene`, the track's ends in reference px).
    pub fn editor_gene_press(&mut self, gene: u8, track: (f32, f32), cursor_x: f32) {
        let fraction = self.bibite_editor.as_ref().map(|session| {
            let def = &bibites_core::genome::GENE_DEFS
                [usize::from(gene).min(bibites_core::genome::N_GENES - 1)];
            let value =
                session.model.genes()[usize::from(gene).min(bibites_core::genome::N_GENES - 1)];
            (value - def.min) / (def.max - def.min)
        });
        self.press_slider(fraction, track, cursor_x);
        if let Some(session) = self.bibite_editor.as_mut() {
            session.view.drag = Some((gene, track.0 as u16, track.1 as u16));
            session.view.focus = None;
        }
        self.editor_gene_slide(cursor_x);
    }

    /// The held slider follows the cursor (`Slider.UpdateDrag`).
    pub fn editor_gene_slide(&mut self, cursor_x: f32) {
        if self.bibite_editor.is_none() {
            return;
        }
        let Some(x) = self.slider_x(cursor_x) else {
            return;
        };
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        let Some((gene, x0, x1)) = session.view.drag else {
            return;
        };
        let gene = usize::from(gene).min(bibites_core::genome::N_GENES - 1);
        let value = crate::template_editor_ui::value_at(gene, f32::from(x0), f32::from(x1), x);
        session.model.set_gene(gene, value);
    }

    /// Whether a gene slider of the editor is held.
    #[must_use]
    pub fn editor_gene_dragging(&self) -> bool {
        self.bibite_editor
            .as_ref()
            .is_some_and(|session| session.view.drag.is_some())
    }

    /// The held slider was let go.
    pub fn editor_gene_release(&mut self) {
        if let Some(session) = self.bibite_editor.as_mut() {
            session.view.drag = None;
        }
    }

    /// The mouse wheel over the editor scrolls the genes list a row a notch (up is positive); over the Brain tab it zooms the canvas
    /// and scrolls its lists (`cursor` in window px).
    pub fn editor_wheel(&mut self, cursor: Vec2, notches: f32) {
        use crate::template_editor_ui::{Tab, max_scroll_rows};
        let max = max_scroll_rows(self.camera.screen.x, self.camera.screen.y);
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        if session.view.tab == Tab::Brain {
            self.editor_brain_wheel(cursor, notches);
            return;
        }
        if session.view.tab != Tab::Genes || notches == 0.0 {
            return;
        }
        let rows = &mut session.view.scroll_rows;
        *rows = if notches > 0.0 {
            (*rows).min(max).saturating_sub(1)
        } else {
            (*rows + 1).min(max)
        };
    }

    /// Typing into the editor's focused text field: characters and Backspace edit it, Ctrl + V pastes, Enter leaves the name field
    /// and breaks a line in the description.
    pub(super) fn edit_editor_text(&mut self, input: &FrameInput) {
        use crate::template_editor_ui::{TextField, type_into};
        // The Brain tab's keys and clock, and what is typed into its label and filter fields.
        self.editor_brain_frame(input);
        if self.editor_brain_type(input) {
            return;
        }
        let keys = self.edit_keys(input);
        let Some(session) = self.bibite_editor.as_mut() else {
            return;
        };
        session.view.idle += input.dt;
        // With nothing focused the typed characters are left to the others (and dropped at the end of the frame).
        let Some(field) = session.view.focus else {
            return;
        };
        let typed = std::mem::take(&mut self.typed);
        let pasted = if input.paste_tag {
            self.clipboard_in.take().unwrap_or_default()
        } else {
            String::new()
        };
        let folder = self.storage.templates_dir();
        let exists = move |name: &str| folder.join(format!("{name}.bb8template")).is_file();
        let (model, view) = (&mut session.model, &mut session.view);
        let mut text = match field {
            TextField::Name => model.name().to_owned(),
            TextField::Description => model.description.clone(),
        };
        let before = text.clone();
        let owner = if field == TextField::Name { 4 } else { 5 };
        if self.edit_caret_owner != owner {
            self.edit_caret_owner = owner;
            self.edit_caret = crate::text_field::Caret::at_end(&text);
        }
        self.edit_caret.clamp(&text);
        // `type_into` decides which characters the field takes; the taken one goes in at the caret.
        let put = |text: &mut String, caret: &mut crate::text_field::Caret, character: char| {
            let mut probe = text.clone();
            type_into(&mut probe, field, character);
            if probe.chars().count() > text.chars().count()
                && let Some(taken) = probe.chars().last()
            {
                if taken == '\n' {
                    caret.insert_newline(text);
                } else {
                    caret.insert(text, &taken.to_string());
                }
            }
        };
        for character in typed.chars().chain(pasted.chars()) {
            put(&mut text, &mut self.edit_caret, character);
        }
        crate::text_field::edit(&mut text, &mut self.edit_caret, "", usize::MAX, keys);
        if input.enter {
            match field {
                TextField::Name => view.focus = None,
                TextField::Description => put(&mut text, &mut self.edit_caret, '\n'),
            }
        }
        if text != before {
            view.idle = 0.0;
            match field {
                TextField::Name => model.set_name(text, exists),
                TextField::Description => {
                    model.description = text;
                    model.any_change = true;
                }
            }
        }
    }

    /// Opens the genome editor on the selected bibite (or a starter genome).
    pub fn open_gene_editor(&mut self) {
        let genome = self
            .selected
            .and_then(|id| self.world.bibites.get(id))
            .map(|record| record.genome.clone())
            .unwrap_or_else(Genome::starter);
        self.editor_genome = Some(genome);
        self.editor_gene = 0;
        self.panels.open(crate::ui::PanelKind::GeneEditor);
        self.last_action = "genome editor opened".to_owned();
    }

    /// Opens the brain editor on the selected bibite (or a starter brain).
    pub fn open_brain_editor(&mut self) {
        let brain = self
            .selected
            .and_then(|id| self.world.bibites.get(id))
            .map(|record| record.brain.clone())
            .unwrap_or_else(Brain::starter);
        self.editor_node = 0;
        self.editor_prev_node = 0;
        self.editor_validation.clear();
        self.editor_brain = Some(brain);
        self.panels.open(crate::ui::PanelKind::BrainEditor);
        self.last_action = "brain editor opened".to_owned();
    }

    /// Rows `(name, value)` for the genome editor list.
    #[must_use]
    pub fn gene_editor_rows(&self) -> Vec<(String, f32)> {
        let Some(genome) = &self.editor_genome else {
            return Vec::new();
        };
        bibites_core::genome::ALL_GENES
            .iter()
            .enumerate()
            .map(|(index, gene)| (gene.def().display_name.to_owned(), genome.values()[index]))
            .collect()
    }

    pub(super) fn adjust_editor_gene(&mut self, delta: i32) {
        let Some(genome) = self.editor_genome.as_mut() else {
            return;
        };
        let genes = bibites_core::genome::ALL_GENES;
        let index = self.editor_gene.min(genes.len() - 1);
        let gene = genes[index];
        let def = gene.def();
        let step = (def.max - def.min) * 0.01 * f32::from(delta as i16);
        let value = (genome.values()[index] + step).clamp(def.min, def.max);
        genome.set_gene(gene, value);
        self.last_action = format!("gene {} = {value:.3}", def.display_name);
    }

    pub(super) fn editor_randomize_genome(&mut self) {
        if let Some(genome) = self.editor_genome.as_mut() {
            let mut rng = bibites_core::rng::Rng::from_seed(0x5EED_0001);
            genome.randomize_in_place(&mut rng);
            self.last_action = "genome randomized".to_owned();
        }
    }

    pub(super) fn editor_mutate_gene(&mut self) {
        let Some(genome) = self.editor_genome.as_mut() else {
            return;
        };
        let genes = bibites_core::genome::ALL_GENES;
        let index = self.editor_gene.min(genes.len() - 1);
        let gene = genes[index];
        let mut rng = bibites_core::rng::Rng::from_seed(0x5EED_0002);
        let factor = bibites_core::genome::MutationFactor::default();
        let value = genome.mutate_gene(gene, &mut rng, &self.world.settings, &factor);
        self.last_action = format!("gene {} mutated -> {value:.3}", gene.def().display_name);
    }

    pub(super) fn editor_add_node(&mut self) {
        if let Some(brain) = self.editor_brain.as_mut()
            && let Some(index) = brain.add_hidden_node(bibites_core::brain::NodeType::Sigmoid, None)
        {
            self.editor_node = index;
            self.last_action = format!("brain node added {index}");
        }
    }

    pub(super) fn editor_remove_node(&mut self) {
        if let Some(brain) = self.editor_brain.as_mut()
            && brain.remove_hidden_node(self.editor_node)
        {
            // Indices shift after a removal; restart the selection.
            self.editor_node = 0;
            self.editor_prev_node = 0;
            self.last_action = "brain node removed".to_owned();
        }
    }

    pub(super) fn editor_add_synapse(&mut self) {
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        // Connect the previously selected node to the selected one (the game
        // adds a synapse from a node's panel to another clicked node).
        let (from, to) = (self.editor_prev_node, self.editor_node);
        if from == to {
            self.last_action = "select two different nodes first".to_owned();
            return;
        }
        match brain.add_synapse_connection(from, to, 0.5, true) {
            Some(index) => self.last_action = format!("synapse {from}->{to} added ({index})"),
            None => self.last_action = format!("cannot connect {from}->{to}"),
        }
    }

    /// Toggles the favourite flag of the species of the panel.
    pub(super) fn species_toggle_favorite(&mut self) {
        self.species_set_favorite();
    }

    /// `SpeciesInfoPanel.SelectRandomOfSpecies`: closes the lineage panel and
    /// selects a random living member (needs at least one).
    pub(super) fn species_select_random_member(&mut self) {
        let Some(entry) = self.species_info_entry() else {
            return;
        };
        let species = entry.id;
        let members: Vec<BibiteId> = self
            .world
            .bibites
            .iter()
            .filter(|(_, record)| !record.body.dead && record.meta.species == Some(species))
            .map(|(id, _)| id)
            .collect();
        if members.is_empty() {
            self.last_action = "species has no living members".to_owned();
            return;
        }
        let pick = members[(self.next_ui_random() % members.len() as u64) as usize];
        self.panels.close(crate::ui::PanelKind::Lineage);
        self.select_bibite(pick);
    }

    /// Edits the connection from the previously selected node to the selected
    /// one (`ConnectionEditPanel`: weight, enabled toggle, remove).
    pub(super) fn editor_edit_synapse(&mut self, edit: SynapseEdit) {
        let (from, to) = (self.editor_prev_node, self.editor_node);
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        let found = brain
            .graph_view()
            .synapses
            .into_iter()
            .find(|synapse| synapse.node_in == from && synapse.node_out == to);
        let Some(synapse) = found else {
            self.last_action = format!("no connection {from}->{to}");
            return;
        };
        match edit {
            SynapseEdit::Weight(delta) => {
                let weight = (synapse.weight + delta).clamp(-5.0, 5.0);
                if brain.set_synapse_weight(synapse.index, weight) {
                    self.last_action = format!("connection {from}->{to} weight {weight:.2}");
                }
            }
            SynapseEdit::Toggle => {
                if brain.set_synapse_enabled(synapse.index, !synapse.enabled) {
                    self.last_action = format!(
                        "connection {from}->{to} {}",
                        if synapse.enabled {
                            "disabled"
                        } else {
                            "enabled"
                        }
                    );
                }
            }
            SynapseEdit::Remove => {
                if brain.remove_synapse_at(synapse.index) {
                    self.last_action = format!("connection {from}->{to} removed");
                }
            }
        }
    }

    /// Cycles the selected hidden node through the activation functions
    /// (`NodeEditPanel` function dropdown).
    pub(super) fn editor_cycle_node_type(&mut self) {
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        let Some(current) = brain.node_type(self.editor_node) else {
            return;
        };
        let mut next = current as u8;
        loop {
            next = if next >= 13 { 1 } else { next + 1 };
            if let Some(kind) = bibites_core::brain::NodeType::from_u8(next) {
                if brain.set_hidden_node_type(self.editor_node, kind) {
                    self.last_action = format!("node {} -> {}", self.editor_node, kind.name());
                } else {
                    self.last_action = "only hidden nodes can change function".to_owned();
                }
                break;
            }
        }
    }

    /// Adjusts the selected node's bias by +/-0.25 within the editor's bounds
    /// (`NodeEditPanel`: Inhibitory 0.0001..10, SoftLatch 0.0001..1000,
    /// everything else -5..5).
    pub(super) fn editor_adjust_bias(&mut self, direction: f32) {
        use bibites_core::brain::NodeType;
        let Some(brain) = self.editor_brain.as_mut() else {
            return;
        };
        let (Some(kind), Some(records)) = (
            brain.node_type(self.editor_node),
            Some(brain.to_node_records()),
        ) else {
            return;
        };
        let Some(record) = records.get(self.editor_node) else {
            return;
        };
        let (low, high) = match kind {
            NodeType::Inhibitory => (0.0001, 10.0),
            NodeType::SoftLatch => (0.0001, 1000.0),
            _ => (-5.0, 5.0),
        };
        let bias = (record.base_activation + 0.25 * direction).clamp(low, high);
        if brain.set_node_bias_at(self.editor_node, bias) {
            self.last_action = format!("node {} bias {bias:.2}", self.editor_node);
        }
    }

    pub(super) fn editor_validate_brain(&mut self) {
        if let Some(brain) = &self.editor_brain {
            let validation = brain.validate_editor();
            self.editor_validation = if validation.errors.is_empty() {
                format!("valid ({} floating)", validation.floating_hidden.len())
            } else {
                validation.errors.join("; ")
            };
            self.last_action = self.editor_validation.clone();
        }
    }

    pub(super) fn editor_save_template(&mut self) {
        let Some(brain) = self.editor_brain.clone() else {
            return;
        };
        let genome = self.editor_genome.clone().unwrap_or_else(Genome::starter);
        let mut loaded = bibites_io::LoadedGenome::starter_template("viewer-editor");
        loaded.genome = genome;
        loaded.brain = brain;
        for (innovation, (x, y)) in &self.editor_anchors {
            loaded.template.set_node_anchor(*innovation, *x, *y);
        }
        if let Err(error) = self.storage.ensure_layout() {
            self.last_action = format!("template save failed: {error}");
            return;
        }
        let path = self
            .storage
            .templates_dir()
            .join("viewer-editor.bb8template");
        let result = loaded
            .to_json()
            .map_err(|error| error.to_string())
            .and_then(|json| std::fs::write(&path, json).map_err(|error| error.to_string()));
        match result {
            Ok(()) => self.last_action = format!("template saved {}", path.display()),
            Err(error) => self.last_action = format!("template save failed: {error}"),
        }
    }

    pub(super) fn editor_load_template(&mut self) {
        let path = self
            .storage
            .templates_dir()
            .join("viewer-editor.bb8template");
        match bibites_io::load_template(&path) {
            Ok(loaded) => {
                self.editor_genome = Some(loaded.genome);
                self.editor_brain = Some(loaded.brain);
                self.editor_anchors = loaded
                    .template
                    .node_anchors
                    .iter()
                    .map(|(innovation, anchor)| {
                        let (x, y) = anchor.position();
                        (*innovation, (x, y))
                    })
                    .collect();
                self.last_action = format!("template loaded {}", path.display());
            }
            Err(error) => self.last_action = format!("template load failed: {error}"),
        }
    }

    /// Anchors the selected brain node at a deterministic editor position.
    pub fn editor_anchor_node(&mut self) {
        let Some(brain) = &self.editor_brain else {
            return;
        };
        let graph = brain.graph_view();
        let Some(node) = graph.nodes.get(self.editor_node) else {
            return;
        };
        let innovation = node.innovation;
        let x = 30.0 + (self.editor_node % 14) as f32 * 55.0;
        let y = 60.0 + (self.editor_node / 14) as f32 * 44.0;
        self.editor_anchors.insert(innovation, (x, y));
        self.last_action = format!("anchored node {innovation}");
    }

    /// Opens the scenario editor with a working copy of the settings.
    pub fn open_scenario_editor(&mut self) {
        self.editor_settings = Some(self.world.settings.clone());
        self.editor_dirty = false;
        self.panels.open(crate::ui::PanelKind::ScenarioEditor);
        self.last_action = "scenario editor opened".to_owned();
    }

    /// Edits one setting key in the editor working copy.
    pub fn editor_set(&mut self, key: &str, value: bibites_core::settings::SettingValue) -> bool {
        let Some(settings) = self.editor_settings.as_mut() else {
            return false;
        };
        let applied = settings
            .independents
            .set_by_key(key, value)
            .or_else(|| settings.scenario.set_by_key(key, value));
        self.editor_dirty = applied.is_some();
        applied.is_some()
    }

    /// Applies the working copy; structural changes are staged until Save.
    pub fn apply_editor_settings(&mut self) {
        let Some(settings) = self.editor_settings.clone() else {
            return;
        };
        match self.world.apply_settings(settings) {
            Ok(()) => {
                self.editor_dirty = false;
                self.last_action = "editor settings applied".to_owned();
            }
            Err(error) => {
                self.last_action = format!("structural settings staged: {error}");
            }
        }
    }

    /// Persists the edited settings into the source scenario (in place).
    pub fn save_editor_scenario(&mut self) {
        let Some(path) = self.source_scenario.clone() else {
            self.last_action = "editor save: no source scenario".to_owned();
            return;
        };
        let Some(settings) = self.editor_settings.clone() else {
            return;
        };
        let result = (|| {
            let mut bundle =
                bibites_io::load_scenario_bundle(&path).map_err(|error| error.to_string())?;
            bundle.settings_file.scenario = settings.scenario.clone();
            bundle.settings_file.recommended = Some(settings.independents.clone());
            bundle.settings_file.materials = settings.materials;
            bibites_io::storage::update_scenario_settings(&path, &bundle.settings_file)
                .map_err(|error| error.to_string())
        })();
        match result {
            Ok(()) => {
                self.editor_dirty = false;
                self.last_action = format!("scenario saved {}", path.display());
            }
            Err(error) => self.last_action = format!("editor save failed: {error}"),
        }
    }

    /// Adds a default-ish zone to the world (scenario editor).
    pub fn editor_add_zone(&mut self) {
        let zone = bibites_core::settings::ZoneSettings {
            fertility: 1.0,
            biomass_density: 1.0,
            ..Default::default()
        };
        match self.world.add_zone(zone) {
            Ok(id) => {
                self.editor_dirty = true;
                self.last_action = format!("zone added {id}");
            }
            Err(error) => self.last_action = format!("add zone failed: {error}"),
        }
    }

    /// Removes the last zone (scenario editor); ids become stale afterwards.
    pub fn editor_remove_zone(&mut self) {
        let Some(zone) = self.world.zones.zones.last() else {
            return;
        };
        let id = zone.id;
        match self.world.remove_zone(id) {
            Ok(removed) => {
                self.editor_dirty = true;
                self.last_action = format!("zone removed ({removed} pellets cleared)");
            }
            Err(error) => self.last_action = format!("remove zone failed: {error}"),
        }
    }

    /// Applies fertility/biomass to a zone by list index (re-read after edits).
    #[cfg(test)] // The live zone editor dispatches its fields through ZoneEdit actions.
    pub fn editor_apply_zone(&mut self, index: usize, fertility: f32, density: f32) -> bool {
        let Some(zone) = self.world.zones.zones.get(index) else {
            return false;
        };
        let id = zone.id;
        let mut config = zone.config.0.clone();
        config.fertility = fertility.clamp(0.001, 100.0);
        config.biomass_density = density.clamp(0.001, 100.0);
        match self.world.apply_zone_settings(id, config) {
            Ok(()) => {
                self.editor_dirty = true;
                self.last_action = format!("zone {id} updated");
                true
            }
            Err(error) => {
                self.last_action = format!("zone update failed: {error}");
                false
            }
        }
    }

    /// Rebuilds the lineage tree snapshot used by the graph panel.
    pub fn refresh_lineage(&mut self) {
        // The members are counted again first: the registry keeps its counts at the tick boundary, and a world that was
        // just loaded (or is paused) has not had one, so every species would say it has none.
        self.world.reconcile_species_counts();
        self.lineage = Some(self.world.species.lineage_tree());
        self.lineage_species = self.world.species.species_list();
        self.species_selected = self
            .species_selected
            .min(self.lineage_species.len().saturating_sub(1));
        self.lineage_selected = None;
        // `LineageTreePanel.BuildTree`: the tree is laid out afresh and fits the view (or the mesh is made again).
        self.rebuild_lineage_view();
        self.last_action = "lineage refreshed".to_owned();
    }

    /// Selects a species list row and mirrors it into the lineage graph.
    pub fn select_species(&mut self, index: usize) {
        if index >= self.lineage_species.len() {
            return;
        }
        let id = self.lineage_species[index].id;
        self.select_species_info(Some(id));
        self.species_selected = index;
        self.last_action = format!("species {}", self.lineage_species[index].name);
    }

    /// Selected species entry, when available.
    #[cfg(test)]
    #[must_use]
    pub fn selected_species_entry(&self) -> Option<&bibites_core::species::SpeciesListEntry> {
        self.lineage_species.get(self.species_selected)
    }

    /// Selected lineage record (`species`, parents/children counts).
    #[cfg(test)]
    #[must_use]
    pub fn selected_lineage(&self) -> Option<bibites_core::species::LineageSelection> {
        let tree = self.lineage.as_ref()?;
        let index = self.lineage_selected?;
        let id = tree.nodes.get(index)?.id;
        self.world.species.selected_lineage(id)
    }

    /// Refreshes the cached save/load browser rows.
    pub fn refresh_save_entries(&mut self) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        // The fallback browser shows the metadata of its first rows only; a folder of a thousand autosaves must not be opened zip by zip on
        // every refresh (a freeze of seconds on F5, on Load Game and after a delete).
        match browser.refresh_save_entries_head(self.include_autosaves, SAVE_BROWSER_ROWS) {
            Ok(rows) => {
                self.save_entries = rows;
                self.save_selected = self
                    .save_selected
                    .min(self.save_entries.len().saturating_sub(1));
                self.last_action = format!("{} save(s)", self.save_entries.len());
            }
            Err(error) => self.last_action = format!("refresh saves failed: {error}"),
        }
    }

    /// Refreshes cached content lists after importing a save, bibite or template.
    pub fn refresh_imported_content(&mut self) {
        self.refresh_save_entries();
        self.template_names = std::cell::OnceCell::new();
        if self.panels.is_open(crate::ui::PanelKind::ChallengePicker) {
            self.open_challenge_picker();
        }
    }

    /// Loads a save from the browser (panel row activation).
    pub fn load_save_path(&mut self, path: &std::path::Path) -> bool {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        // `CheckTemplatesOfArchive`: the templates the save brings that the player does not have go to their folders.
        let added = browser.restore_missing_templates(path);
        // `LoadWorld`: a save older than the game can update from is refused with an error popup; one that needs updating is loaded with a warning.
        let version = bibites_io::storage::save_version(path);
        let compat = version.map(bibites_io::version::save_compat);
        if let (Some(version), Some(bibites_io::version::SaveCompat::Incompatible)) =
            (version, compat)
        {
            self.error_popups.push((
                "Save System".to_owned(),
                format!(
                    "This save file is from an earlier version. ({version}) that is incompatible with the present version ({}).",
                    bibites_io::version::PRESENT
                ),
            ));
            self.last_action = format!("load failed: save version {version} is incompatible");
            return false;
        }
        let contents = match browser.load_world(path) {
            Ok(contents) => contents,
            Err(error) => {
                self.last_action = format!("load failed: {error}");
                return false;
            }
        };
        match World::from_contents(contents) {
            Ok(mut world) => {
                // A loaded world starts serial: it keeps the worker count of the one it replaces.
                world.set_threads(self.world.threads());
                resume_spawner_of_loaded_world(&mut world, &self.storage);
                self.world = world;
                self.undo.clear();
                self.undo_drag = None;
                self.tail_states = initial_tail_states(&self.world);
                self.selected = None;
                self.selected_egg = None;
                self.selection = None;
                self.follow_selected = false;
                self.multi = None;
                self.selected_tool = None;
                self.tool_panel_open = false;
                self.tool_drag = None;
                self.placer = None;
                self.template_pick = None;
                self.placer_pause = None;
                self.forget_zone_editor();
                self.after_world_loaded();
                self.refresh_overlay(1.0);
                self.last_action = format!("loaded {}", path.display());
                if let (Some(version), Some(bibites_io::version::SaveCompat::Updated)) =
                    (version, compat)
                {
                    // The game raises a dialog: "...changes were made to the save files structure since this version. However it seems like it might be compatible...".
                    self.last_action = format!(
                        "{}; saved by {version}: the files' structure changed since, so it was updated and might still run into issues",
                        self.last_action
                    );
                }
                if !added.is_empty() {
                    // The game raises a dialog here ("This file contained one or more bibite templates that you did not posses...").
                    self.last_action = format!(
                        "{}; templates added to your folder: {}",
                        self.last_action,
                        added.join(", ")
                    );
                }
                true
            }
            Err(error) => {
                self.last_action = format!("load failed: {error}");
                false
            }
        }
    }

    /// `SimulationManager` (cs:69): `PauseAfterLoad` pauses the freshly loaded
    /// world.
    pub(super) fn after_world_loaded(&mut self) {
        self.autosave_progress = 0.0;
        // The scene is built again: the Expanded Brain View is closed (its canvas place and graph type are the old scene's).
        self.close_expanded_brain();
        self.expanded_pan = [0.0, 0.0];
        self.expanded_graph = crate::expanded_brain::GraphType::Linear;
        self.expanded_settings_open = false;
        self.panels.close(crate::ui::PanelKind::ExpandedSettings);
        // A load issued from the pause menu (it stays open under the Load Game panel) ends both: the scene is built again and
        // `UINavigationManager.OnSceneChange` empties the Escape stack, so the menu's pause (a fresh `TimeController` runs) is not
        // given back to the old state when it closes.
        if self.panels.is_open(crate::ui::PanelKind::Escape) {
            self.panels.close(crate::ui::PanelKind::Escape);
            self.paused = false;
            self.accumulator = 0.0;
        }
        self.panels.close(crate::ui::PanelKind::LoadGame);
        self.escape_pause = None;
        if self.prefs.pause_after_load {
            self.paused = true;
            self.accumulator = 0.0;
        }
    }

    /// Deletes a save and refreshes the browser rows.
    pub fn delete_save_path(&mut self, path: &std::path::Path) -> bool {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.delete_save(path, false) {
            Ok(_rows) => {
                self.refresh_save_entries();
                // The Save Game panel's list follows (`SaveGamePanel.DeleteSelectedSave`).
                self.save_panel_after_delete(path);
                self.last_action = "save deleted".to_owned();
                true
            }
            Err(error) => {
                self.last_action = format!("delete failed: {error}");
                false
            }
        }
    }

    /// Applies a value emitted by a captured toggle/slider/dropdown.
    pub fn apply_control_value(
        &mut self,
        control: &crate::ui_runtime::RuntimeControl,
        value: crate::ui::ControlValue,
    ) {
        self.apply_control_by_key(&control.session, &control.path, &control.label, value);
    }

    /// Opens a captured dropdown for item selection: its list hangs under the control (`scale` is
    /// the UI scale the control's rectangle is in px of).
    pub fn open_dropdown(&mut self, control: &crate::ui_runtime::RuntimeControl, scale: f32) {
        let options = control.option_labels().to_vec();
        if options.is_empty() {
            return;
        }
        let selected = control
            .value
            .as_ref()
            .and_then(|meta| meta.selected_index)
            .map_or(0, |index| index as usize);
        let scale = scale.max(f32::EPSILON);
        let anchor = control.rect.map(|value| value / scale);
        self.dropdown_open = Some(crate::dropdown::Open::new(
            crate::ui::DropdownTarget::Captured,
            anchor,
            options
                .iter()
                .map(|label| crate::dropdown::Choice::plain(label.clone()))
                .collect(),
            selected,
            crate::dropdown::ROBOTO,
        ));
        self.dropdown = Some(DropdownState {
            options,
            rect: control.rect,
            session: control.session.clone(),
            path: control.path.clone(),
            label: control.label.clone(),
        });
    }

    /// Picks an option from the open dropdown.
    pub fn pick_dropdown_choice(&mut self, index: u32) {
        let Some(dropdown) = self.dropdown.take() else {
            return;
        };
        self.apply_control_by_key(
            &dropdown.session,
            &dropdown.path,
            &dropdown.label,
            crate::ui::ControlValue::Choice(index),
        );
    }

    pub(super) fn apply_control_by_key(
        &mut self,
        session: &str,
        path: &str,
        label: &str,
        value: crate::ui::ControlValue,
    ) {
        use crate::ui::ControlValue;
        let key = format!("{session} {path} {label}").to_ascii_lowercase();
        let flag = match value {
            ControlValue::Flag(flag) => Some(flag),
            ControlValue::Choice(choice) => Some(choice != 0),
            ControlValue::Integer(int) => Some(int != 0),
            _ => None,
        };
        let number = match value {
            ControlValue::Float(float) => Some(float),
            ControlValue::Integer(int) => Some(int as f32),
            ControlValue::Choice(choice) => Some(choice as f32),
            _ => None,
        };
        if key.contains("world_settings") || key.contains("dynamic_parameters") {
            self.apply_world_captured_setting(&key, label, value);
            return;
        }
        if key.contains("settings") && self.set_pref_by_key(&key, value) {
            return;
        }
        if self.editor_settings.is_some() {
            let structural =
                key.contains("simulationsize") || key.contains("size of the simulation");
            let editor_key = if key.contains("biomass") {
                Some("biomassDensity")
            } else if key.contains("fertility") || key.contains("pelletgrowth") {
                Some("pelletGrowth")
            } else if structural {
                Some("SimulationSize")
            } else {
                None
            };
            if let Some(editor_key) = editor_key {
                let number = match value {
                    ControlValue::Float(float) => Some(float),
                    ControlValue::Integer(int) => Some(int as f32),
                    ControlValue::Choice(choice) => Some(choice as f32),
                    _ => None,
                };
                if let Some(number) = number {
                    self.editor_set(
                        editor_key,
                        bibites_core::settings::SettingValue::Float(number),
                    );
                }
                self.last_action = format!("editor {editor_key} = {value:?}");
                return;
            }
        }
        if key.contains("grid") {
            if let Some(flag) = flag {
                self.scene_options.grid = flag;
            }
        } else if key.contains("pheromone") {
            if let Some(flag) = flag {
                self.scene_options.pheromones = flag;
            }
        } else if key.contains("pellet") {
            if let Some(flag) = flag {
                self.scene_options.pellets = flag;
            }
        } else if key.contains("zone") || key.contains("fertility") {
            if let Some(flag) = flag {
                self.scene_options.zones = flag;
            }
        } else if key.contains("hud") {
            if let Some(flag) = flag {
                self.show_hud = flag;
            }
        } else if key.contains("tps") || key.contains("speed") {
            if let Some(number) = number {
                // Through the world, which changes the tick's length with the setting (the clock and the bodies must agree).
                if let Err(error) = self
                    .world
                    .set_sim_tps(number.round().clamp(1.0, 1000.0) as u32)
                {
                    self.last_action = format!("{label}: {error}");
                    return;
                }
            }
        }
        self.last_action = format!("set {label} = {value:?}");
        self.refresh_overlay(1.0);
    }

    /// Quick-saves and restores through the local storage `saves` directory.
    #[cfg(test)]
    pub(super) fn quick_save_path(&self) -> PathBuf {
        self.storage.saves_dir().join("quick.zip")
    }

    pub(super) fn load_quick_save(&mut self) {
        let browser = bibites_io::storage::SaveBrowser::new(self.storage.clone());
        match browser.quick_load() {
            Ok(contents) => match World::from_contents(contents) {
                Ok(mut world) => {
                    world.set_threads(self.world.threads());
                    resume_spawner_of_loaded_world(&mut world, &self.storage);
                    self.world = world;
                    self.undo.clear();
                    self.undo_drag = None;
                    self.tail_states = initial_tail_states(&self.world);
                    self.selected = None;
                    self.selected_egg = None;
                    self.selection = None;
                    self.follow_selected = false;
                    self.multi = None;
                    self.selected_tool = None;
                    self.tool_panel_open = false;
                    self.tool_drag = None;
                    self.placer = None;
                    self.template_pick = None;
                    self.placer_pause = None;
                    self.forget_zone_editor();
                    self.after_world_loaded();
                    self.refresh_overlay(1.0);
                    self.last_action = "loaded quick save".to_owned();
                }
                Err(error) => self.last_action = format!("load failed: {error}"),
            },
            Err(error) => self.last_action = format!("load failed: {error}"),
        }
    }

    /// Spawns a starter-template bibite at the camera centre (toolbar action).
    pub(super) fn spawn_bibite_at_cursor(&mut self) {
        let pos = self.camera.center;
        let spawned = self
            .world
            .spawn_bibite_by_template_path(
                "starter",
                GrowthAtSpawn::Adult,
                Tagging::NoTagging,
                "",
                pos,
            )
            .or_else(|_| {
                // No named template in this world: clone the first living
                // bibite's template source (game "spawn from current" behaviour).
                let source = self
                    .world
                    .live_bibite_ids()
                    .first()
                    .copied()
                    .and_then(|id| self.world.bibite_template_source(id));
                match source {
                    Some(template) => self
                        .world
                        .spawn_template_at(
                            &template,
                            pos,
                            None,
                            GrowthAtSpawn::Adult,
                            Tagging::NoTagging,
                            "",
                        )
                        .map(|spawned| match spawned {
                            bibites_core::world::TemplateSpawn::Bibite(id) => id,
                            bibites_core::world::TemplateSpawn::Egg(_) => {
                                self.world.live_bibite_ids()[0]
                            }
                        }),
                    None => Err(bibites_core::Error::InvalidData(
                        "no local template or living bibite to copy".to_owned(),
                    )),
                }
            });
        match spawned {
            Ok(id) => {
                self.last_action = format!("spawned bibite {id}");
                self.refresh_overlay(1.0);
            }
            Err(error) => self.last_action = format!("spawn failed: {error}"),
        }
    }

    /// KILL inspector/toolbar action.
    pub(super) fn kill_selected(&mut self) {
        // `GUIManager.TryKillTarget`: a selected colour killer is destroyed (the two towers have
        // no case there).
        if let Some(id) = self.selected_tool_id()
            && matches!(
                self.world.tools.get(id),
                Some(bibites_core::tools::Tool::Killer(_))
            )
        {
            self.remove_selected_tool();
            return;
        }
        // `GUIManager.TryKillTarget` / `BibiteStatsPanel.KillCurrentBibite`: a selected
        // egg is aborted; a living bibite dies and stays selected as a corpse (a
        // second kill explodes it into meat).
        if let Some(egg) = self.selected_egg
            && self.world.abort_egg(egg)
        {
            self.last_action = format!("aborted egg {egg}");
            self.refresh_overlay(1.0);
            return;
        }
        if let Some(id) = self.selected
            && self.world.kill_or_explode_bibite(id)
        {
            if self.world.bibites.get(id).is_none() {
                self.selected = None;
                self.selection = None;
                self.follow_selected = false;
            }
            self.last_action = format!("killed {id}");
            self.refresh_overlay(1.0);
        }
    }

    /// Applies/resets viewer+sim settings and persists them for the menu.
    pub(super) fn persist_settings(&mut self, reset: bool) {
        if reset {
            self.scene_options = SceneOptions {
                grid: false,
                ..SceneOptions::default()
            };
            self.show_hud = true;
            // Through the world: the tick's length follows the setting.
            let _ = self.world.set_sim_tps(30);
        }
        let settings = crate::menu::MenuSettings {
            grid: self.scene_options.grid,
            zones: self.scene_options.zones,
            pellets: self.scene_options.pellets,
            pheromones: self.scene_options.pheromones,
            hud: self.show_hud,
            sim_tps: self.world.settings.sim_tps,
        };
        if let Some(parent) = Path::new("target").parent() {
            let _ = parent;
        }
        let settings_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("viewer-menu-settings.txt");
        match crate::menu::save_settings(&settings_path, settings) {
            Ok(()) => {
                self.last_action = if reset {
                    "settings reset"
                } else {
                    "settings applied"
                }
                .to_owned()
            }
            Err(error) => self.last_action = format!("settings save failed: {error}"),
        }
    }

    /// Applies the active tool at a world position (placer/tower/killer).
    pub fn apply_tool(&mut self, pos: Vec2) {
        match self.tool {
            crate::ui::ToolKind::Pellet => {
                let spawned = self.world.place_pellets_like_game(
                    self.tool_settings.material,
                    pos,
                    self.tool_settings.pellet_count,
                    self.tool_settings.pellet_energy,
                );
                self.pellet_last_placement = Some(pos);
                self.last_action = format!("placed {} pellet(s)", spawned.len());
            }
            // `EffectTower.Place`: the tower goes down where the cursor is, follows no zone (its
            // panel's dropdown sets one), is placed once (unlike the pellet painter) and becomes
            // the selected target, which opens its panel.
            crate::ui::ToolKind::Tower => {
                let id = self.world.place_rad_tower_at(pos, None);
                self.last_action = "placed radiation tower".to_owned();
                self.tool = crate::ui::ToolKind::Inspect;
                self.select_placed_tool(id);
            }
            crate::ui::ToolKind::PheroTower => {
                let id = self.world.place_phero_tower_at(pos, None);
                self.last_action = "placed pheromone tower".to_owned();
                self.tool = crate::ui::ToolKind::Inspect;
                self.select_placed_tool(id);
            }
            // `ColorKiller.Place` does not select the killer: its panel opens when it is clicked.
            crate::ui::ToolKind::Killer => {
                self.world.place_color_killer_at(pos, None);
                self.last_action = "placed colour killer".to_owned();
                self.tool = crate::ui::ToolKind::Inspect;
            }
            crate::ui::ToolKind::Inspect => {}
        }
        self.refresh_overlay(1.0);
    }

    /// Centres the camera on the selected bibite (selecting the first living
    /// one when nothing is selected). Used by `--center-on-selected`/`C`.
    pub fn center_on_selected(&mut self) -> bool {
        if self.selected.is_none() {
            self.select_first();
        }
        let Some(id) = self.selected else {
            return false;
        };
        let Some(motion) = self.world.bibites.motion(id) else {
            return false;
        };
        self.camera.center = motion.pos;
        self.view_mode = ViewMode::Manual;
        true
    }

    /// Selects the most recently placed tower or colour killer and opens its panel (headless
    /// verification helper, `--select-tool`).
    pub fn select_last_tool(&mut self) -> bool {
        let Some(save_id) = self
            .world
            .tools
            .tools()
            .last()
            .map(bibites_core::tools::Tool::save_id)
        else {
            return false;
        };
        self.select_tool(save_id);
        self.selected_tool == Some(save_id)
    }

    /// Selects the first living bibite (headless demo/verification helper).
    pub fn select_first(&mut self) -> bool {
        self.multi = None;
        self.selected_egg = None;
        let id = self
            .world
            .bibites
            .iter()
            .find(|(_, record)| !record.is_corpse)
            .map(|(id, _)| id);
        self.selected = id;
        self.selection = id.and_then(|id| SelectionPanel::collect(&self.world, id));
        self.status_bar_scale = self.selection.as_ref().map_or(1.0, |panel| panel.size);
        id.is_some()
    }

    /// Advances the simulation by at most `frame_dt` seconds of wall time,
    /// scaled by the speed multiplier, using the world's fixed timestep.
    ///
    /// This is the *only* place the viewer ticks the world, and it calls
    /// [`World::tick`] with no other state changes, so playback is
    /// bit-identical to a headless `world.run(n)`.
    /// Smoothly approaches the wheel-zoom target while keeping the cursor anchor.
    pub(super) fn update_zoom(&mut self, dt: f32) {
        let Some(target) = self.zoom_target else {
            return;
        };
        let current = self.camera.zoom;
        if !(current.is_finite() && current > 0.0 && target.is_finite() && target > 0.0) {
            self.zoom_target = None;
            return;
        }
        let next = crate::render::smooth_zoom(current, target, dt, 0.12);
        let settled = (next - target).abs() <= target * 1e-3;
        let applied = if settled { target } else { next };
        let factor = applied / current;
        self.camera.zoom_at(self.zoom_anchor, factor);
        if settled {
            self.zoom_target = None;
        }
    }

    pub fn advance(&mut self, frame_dt: f32) {
        // The ticks of the last frame may still be running on the helper (the window joins them before it gets here).
        self.join_overlapped_ticks();
        self.ticks_deferred = false;
        if self.world_away {
            self.advance_light(frame_dt);
            return;
        }
        // The player's easter egg settings reach whichever world is running (a loaded one has the defaults).
        self.world.settings.allow_easter_eggs = self.allow_easter_eggs;
        self.world.settings.easter_eggs_period = self.easter_eggs_period;
        // Real time passes whatever is simulated of it (`TimeKeeper` measures against it).
        self.wall_time += f64::from(frame_dt.max(0.0));
        // The pheromone particles follow the game's clock, frame by frame (the scene build does it too, for a world that runs elsewhere).
        crate::phero_particles::advance(
            &self.world,
            self.scene_options.pheromones,
            self.prefs.pheromone_opacity,
        );
        crate::blood_particles::advance(&self.world);
        // `ZoneManager.CountBiomass(1f)`: the Information panel's numbers, once a second of real time.
        self.information.frame(
            self.panels.is_open(crate::ui::PanelKind::Information),
            &self.world,
            frame_dt,
        );
        // Clamp huge frame times (e.g. after dragging the window) so a single
        // stall cannot make the viewer simulate minutes in one frame.
        let dt = frame_dt.clamp(0.0, 0.25);
        // The time the world owes for this frame: a stalled frame owes a couple of frames, not all of its time (SPEC-044).
        let owed_dt = self.frame_pace.debt_secs(f64::from(frame_dt));
        // A selected tower that is gone (another world was loaded) leaves the selection.
        if self.selected_tool.is_some() && self.selected_tool_id().is_none() {
            self.clear_target();
        }
        self.update_ruler();
        // The Graphs and Lineage (species) panels pause the game while open, and so does the Library (`TogglePauseGame("BibiteLibrary")`;
        // while it picks a template for the placer the placer's own pause holds) with the Bibite Editor over it.
        let panel_wants_pause = self.panels.is_open(crate::ui::PanelKind::Graphs)
            || self.panels.is_open(crate::ui::PanelKind::Lineage)
            || (self.panels.is_open(crate::ui::PanelKind::Library)
                && self.template_pick != Some(TemplateUse::PlaceBibite))
            || self.panels.is_open(crate::ui::PanelKind::BibiteEditor)
            // `ExpandedBrainPanel.OpenPanel`: `TogglePauseGame("ExpendedBrainPanel")`.
            || self.expanded_brain.is_some();
        if panel_wants_pause && self.panel_pause.is_none() {
            self.panel_pause = Some(self.paused);
            self.paused = true;
            self.accumulator = 0.0;
        } else if !panel_wants_pause && let Some(previous) = self.panel_pause.take() {
            self.paused = previous;
            self.accumulator = 0.0;
        }
        // Closing the Escape panel (by any route) restores the previous pause.
        if self.escape_pause.is_some() && !self.panels.is_open(crate::ui::PanelKind::Escape) {
            if let Some(previous) = self.escape_pause.take() {
                self.paused = previous;
                self.accumulator = 0.0;
            }
        }
        self.update_zoom(dt);
        self.hud_timer += dt;
        if self.hud_timer >= HUD_REFRESH_SECS {
            self.hud_timer = 0.0;
            self.hud = HudInfo::collect(&mut self.world);
            self.selection = self.collect_selection();
        }
        self.sync_inspector_brain();
        if self.paused {
            // `WaitForSeconds` does not advance while the game is paused.
            self.update_target(0.0);
            // A body held by the pointer or placed by a tool moves while paused: the camera still follows it.
            self.follow_target_camera();
            // `TimeKeeper.Update` notes the pause and keeps the numbers it has.
            self.time_keeper.render_frame(self.wall_time, true);
            self.achievements_frame(frame_dt, false);
            return;
        }
        let fixed = f64::from(self.world.settings.fixed_dt());
        let engine = self.engine_speed();
        self.sync_slow_motion(engine);
        self.accumulator += owed_dt * f64::from(engine);
        if self.overlap_worth_it(fixed) {
            // The owed ticks run on the helper thread while the window draws and presents this frame
            // ([`App::dispatch_overlapped_ticks`]); they stay in the accumulator until then. What follows in this method is about
            // the world as it is now, which is the world this frame draws.
            self.ticks_deferred = true;
        } else {
            // The player's minimum FPS allows a frame `1 / min_fps` seconds; what the last frame spent besides its ticks (drawing,
            // the UI, waiting for the display) is spent again, and what is left is the room for this frame's ticks. The game keeps
            // its frames by running at most one tick a frame (`maximumDeltaTime = fixedDeltaTime`) and by lowering the time scale;
            // here several ticks may run in a frame, and without this a world whose ticks are slow would owe more ticks after every
            // long frame (the frame time is what is added to the accumulator) and the frames would grow without bound.
            let room = (self.prefs.min_fps >= 1).then(|| {
                let rest = (f64::from(frame_dt.max(0.0)) - self.last_tick_secs).max(0.0);
                (1.0 / f64::from(self.prefs.min_fps) - rest).max(0.0)
            });
            let mut spent = 0.0_f64;
            let mut steps = 0_u32;
            let cap = self.catchup_cap();
            // SPEC-046: the frame's ticks are timed for the frame log only when it is on.
            let probe_started = super::tick_probe::enabled().then(std::time::Instant::now);
            while self.accumulator >= fixed && steps < cap {
                // One tick always runs when one is owed; more only while the next is expected to fit the room.
                if steps >= 1 && room.is_some_and(|room| spent + self.tick_cost > room) {
                    break;
                }
                // A probe of the pool tuner costs up to twice a tick: only the tick the frame owes anyway may start one (SPEC-044).
                self.world.hold_pool_probes(steps >= 1);
                let started = std::time::Instant::now();
                self.world.tick();
                self.step_autopan(self.world.settings.fixed_dt());
                self.accumulator -= fixed;
                self.sim_ticks += 1;
                steps += 1;
                let took = self.tick_seconds(started.elapsed());
                spent += took;
                // `TimeKeeper.FixedUpdate`: every step that really ran counts towards the ticks per second (a tick is several in the
                // game's slow motion, SPEC-035 D4), at the moment it ran (SPEC-044).
                let step = self.step_dt(self.world.speed());
                self.time_keeper.fixed_ticks_spread(
                    self.wall_time + spent - took,
                    self.wall_time + spent,
                    self.world.steps_last_tick(),
                    step,
                );
                self.tick_cost = crate::pacing::next_tick_cost(self.tick_cost, took);
            }
            self.last_tick_secs = spent;
            if let Some(started) = probe_started {
                let nanos = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
                super::tick_probe::note(&self.world, u64::from(steps), nanos);
            }
            if self.accumulator >= fixed {
                // The cap or the room is used up: drop the backlog instead of spiralling.
                self.accumulator = 0.0;
            }
        }
        self.update_target(dt * engine);
        // `CameraManager.LateUpdate`: after the frame's physics ticks, on the target as they left it.
        self.follow_target_camera();
        // `TimeKeeper.Update` hands each measured frame rate to `TimeController.CheckMinFPS`.
        if let Some(present_fps) = self.time_keeper.render_frame(self.wall_time, false) {
            self.check_min_fps(present_fps);
        }
        self.fps = self.time_keeper.fps().round() as i32;
        self.achievements_frame(frame_dt, true);
    }

    /// The most ticks one frame may run: [`MAX_CATCHUP_TICKS`], or, in a world whose ticks are cheap (a world of pellets at rest ticks in tens of microseconds),
    /// as many as fit in half a frame of the minimum FPS at the cost the ticks have had (up to [`MAX_CHEAP_CATCHUP_TICKS`]). The room the pacing gives the ticks
    /// stops a batch when they run long; this is the cap on how many a frame OWES, and at the top time speed (100x of 30 ticks a second is 3,000 ticks a second)
    /// 32 a frame is as far as a 60 Hz display goes in a world that could run twice as fast: the backlog was dropped and the speed stopped at 64x.
    pub(super) fn catchup_cap(&self) -> u32 {
        if self.tick_cost <= 0.0 {
            return MAX_CATCHUP_TICKS;
        }
        let frame = if self.prefs.min_fps >= 1 {
            1.0 / f64::from(self.prefs.min_fps)
        } else {
            1.0 / 15.0
        };
        ((0.9 * frame / self.tick_cost) as u32).clamp(MAX_CATCHUP_TICKS, MAX_CHEAP_CATCHUP_TICKS)
    }

    /// Whether this frame's owed ticks go to the tick helper: always, whatever the size of the world (a world of a few bibites
    /// ticks in microseconds and gains nothing from running beside the drawing, but the hand-off costs next to nothing either),
    /// unless nothing else may have the world, none is owed, or no tick has been timed yet (the first frame runs its ticks
    /// itself: the frame pacing needs what a tick costs to tell how many fit the room).
    pub(super) fn overlap_worth_it(&self, fixed: f64) -> bool {
        self.overlap_ticks
            && self.sim.is_none()
            && !self.world_away
            && !self.ticks_in_flight
            && self.accumulator >= fixed
            && self.tick_cost > 0.0
    }

    /// Tests: the cost every tick counts as in the frame pacing (a model machine), if one was set.
    pub(super) fn model_tick(&self) -> Option<f64> {
        #[cfg(test)]
        {
            self.model_tick_secs
        }
        #[cfg(not(test))]
        {
            None
        }
    }

    /// The window calls this when it begins a frame (after [`App::join_overlapped_ticks`]).
    pub fn begin_frame(&mut self) {
        self.frame_started = Some(std::time::Instant::now());
        self.ui_before_dispatch = 0.0;
    }

    /// The window spent `secs` building the UI (the panels' frame) before this frame's ticks were handed to the helper. In the game the UI costs next to nothing;
    /// here a panel, a selection or a followed bibite can cost milliseconds every frame, and the ticks' room lost them, which does not make those frames any
    /// quicker (SPEC-040 etapa 4: the ticks per second fell when a panel opened).
    pub fn note_ui_time(&mut self, secs: f64) {
        self.ui_before_dispatch += secs.max(0.0);
    }

    /// Hands this frame's owed ticks to the helper thread (see [`crate::tick_overlap`]), to run while the frame is drawn and
    /// presented. Call it after everything that reads the world in the frame (the display list, the UI) and before the drawing;
    /// [`App::join_overlapped_ticks`] takes the world back after the frame is presented, and nothing may read `world` in between.
    /// Does nothing when `advance` ran the ticks itself or none are owed.
    pub fn dispatch_overlapped_ticks(&mut self) {
        if !std::mem::take(&mut self.ticks_deferred) || self.ticks_in_flight {
            return;
        }
        let fixed = f64::from(self.world.settings.fixed_dt());
        let owed = ((self.accumulator / fixed).floor().max(0.0) as u32).min(self.catchup_cap());
        if owed == 0 {
            return;
        }
        // The player's minimum FPS allows a frame `1 / min_fps` seconds. What the frame did before this point (input, the UI's
        // routing, the display list, the UI) is serial with the ticks; the drawing and the wait for the display run beside them,
        // so only the first is taken off the room.
        // The UI built before this point is not taken off the room (SPEC-040 etapa 4): fewer ticks would not make it any quicker.
        let before = (self
            .frame_started
            .map_or(0.0, |started| started.elapsed().as_secs_f64())
            - std::mem::take(&mut self.ui_before_dispatch))
        .max(0.0);
        // A frame whose drawing and display take longer than that (`overlap_hidden`) has the ticks for as long as they last: they run beside it and
        // hold nothing up, and a window that is slow to draw (4K) must not get the simulation less than a small one.
        let room = (self.prefs.min_fps >= 1).then(|| {
            (1.0 / f64::from(self.prefs.min_fps) - before)
                .max(if legacy_pacing() {
                    0.0
                } else {
                    self.overlap_hidden
                        .min(crate::pacing::OVERLAP_HIDDEN_CEILING_SECS)
                })
                .max(0.0)
        });
        let husk = self
            .world_husk
            .take()
            .unwrap_or_else(|| crate::sim_thread::husk_like(&self.world));
        let real = std::mem::replace(&mut self.world, husk);
        let batch = crate::tick_overlap::Batch {
            world: Box::new(real),
            owed,
            room,
            tick_cost: self.tick_cost,
            model_tick_secs: self.model_tick(),
        };
        self.tick_worker
            .get_or_insert_with(crate::tick_overlap::TickWorker::spawn)
            .start(batch);
        self.ticks_in_flight = true;
        self.overlap_dispatched = Some(std::time::Instant::now());
        // (A model machine has no real time to add: its ticks and frames are the model's, and a run must give the same counts every time.)
        let into_frame = if self.model_tick().is_some() {
            0.0
        } else {
            self.frame_started
                .map_or(0.0, |started| started.elapsed().as_secs_f64())
        };
        self.overlap_started_wall = self.wall_time + into_frame;
    }

    /// Takes the world back from the tick helper, waiting for the ticks it is running, and does what `advance` does for every tick
    /// that ran (the counters, the time keeper's ticks per second, the auto-panner, the accumulator). Does nothing when no ticks
    /// are out. Returns the ticks that ran. The window calls it right after `next_frame`; every method that reads the world calls
    /// it first as well, so that a world on the helper can never be read.
    pub fn join_overlapped_ticks(&mut self) -> u32 {
        if !self.ticks_in_flight {
            return 0;
        }
        let beside = self
            .overlap_dispatched
            .take()
            .map_or(0.0, |at| at.elapsed().as_secs_f64());
        let waiting_since = std::time::Instant::now();
        let finished = self
            .tick_worker
            .as_mut()
            .expect("ticks are out, so the helper exists")
            .finish();
        let waited = waiting_since.elapsed().as_secs_f64();
        let (beside, waited) = self
            .model_overlap(finished.spent)
            .unwrap_or((beside, waited));
        self.note_overlap(beside, waited);
        self.overlap_tick_secs += finished.spent;
        self.ticks_in_flight = false;
        let husk = std::mem::replace(&mut self.world, *finished.world);
        self.world_husk = Some(husk);
        let fixed = self.world.settings.fixed_dt();
        for _ in 0..finished.ticks {
            self.step_autopan(fixed);
            self.sim_ticks += 1;
        }
        // `TimeKeeper.FixedUpdate`: every step that really ran counts towards the ticks per second (SPEC-035 D4).
        let step = self.step_dt(self.world.speed());
        self.time_keeper.fixed_ticks_spread(
            self.overlap_started_wall,
            self.overlap_started_wall + finished.spent,
            finished.steps,
            step,
        );
        self.accumulator -= f64::from(finished.ticks) * f64::from(fixed);
        if self.accumulator >= f64::from(fixed) {
            // The cap or the room is used up: drop the backlog instead of spiralling.
            self.accumulator = 0.0;
        }
        self.last_tick_secs = finished.spent;
        self.tick_cost = finished.tick_cost;
        self.joined_ticks += finished.ticks;
        finished.ticks
    }

    /// What a batch of ticks that ran beside `beside` seconds of drawing and display, and made the frame wait `waited` seconds for them, tells the pacing.
    pub(super) fn note_overlap(&mut self, beside: f64, waited: f64) {
        // One stall is not what the display usually takes (SPEC-044): it must not widen the room of the batches that follow.
        self.overlap_hidden =
            crate::pacing::learn_hidden(self.overlap_hidden, beside, &mut self.overlap_stalled_run);
        self.overlap_wait_secs += waited;
        self.overlap_batches += 1;
    }

    /// Tests: a model machine's `(beside, waited)` for a batch of ticks that took `spent` seconds, if the machine has a model display.
    pub(super) fn model_overlap(&self, spent: f64) -> Option<(f64, f64)> {
        #[cfg(test)]
        {
            if self.model_tick_secs.is_some() {
                if let Some(beside) = self.model_beside_secs {
                    return Some((beside, (spent - beside).max(0.0)));
                }
            }
        }
        let _ = spent;
        None
    }

    /// The frame rate `TimeController.CheckMinFPS` is asked about after a measurement of `present_fps`. The game slows the simulation when the frames fall under
    /// the minimum because its ticks and its drawing take turns, so fewer ticks mean quicker frames. Here the ticks run beside the drawing: when the frames of the
    /// window did not wait for them (the drawing and the display held the frame up, a window of 4K on a modest graphics card), fewer ticks would not make the
    /// frames quicker and only slowed the simulation down to a tenth, so the rule is asked as if the frame rate were twice the minimum: it takes nothing off the
    /// time scale and raises it towards the target again.
    ///
    /// The same holds when the frames did wait for the ticks but the ticks of a frame fit in a frame of the minimum (SPEC-042 etapa 4): the ticks' room already
    /// stops a frame's batch at `1 / min_fps`, so frames under the minimum were made slow by something else (a panel, a stall of the machine, the autosave), and
    /// the rule answered every such half second by cutting the time scale in proportion (x80 to x20 at a quarter of the minimum), which then climbed back a
    /// little every half second: the user's "spikes of x10, x20 and slowly back to x80". The measured frame rate goes to the rule as it is only when a frame's
    /// ticks alone outlast a frame of the minimum (one tick longer than the room: fewer ticks, as in the game, are what makes the frames quicker).
    pub(super) fn frame_rate_for_governor(&mut self, present_fps: f32) -> f32 {
        let window = (self.wall_time - self.govern_since).max(1e-3);
        let batches = std::mem::take(&mut self.overlap_batches);
        let waited = std::mem::take(&mut self.overlap_wait_secs);
        let tick_secs = std::mem::take(&mut self.overlap_tick_secs);
        self.govern_since = self.wall_time;
        let minimum = self.prefs.min_fps as f32;
        if !legacy_pacing() && batches > 0 && minimum >= 1.0 && present_fps < minimum {
            let ticks_fit = tick_secs / f64::from(batches) <= 1.0 / f64::from(minimum);
            if waited < 0.05 * window || ticks_fit {
                return 2.0 * minimum;
            }
        }
        present_fps
    }

    /// The ticks the joins have brought in since the last call (the frame's challenge and autosave clocks count them).
    pub fn take_joined_ticks(&mut self) -> u32 {
        std::mem::take(&mut self.joined_ticks)
    }

    /// `CameraManager.LateUpdate`: while a target is followed the camera is put on its position, whatever it is (a bibite, an egg, a tool, a zone, the
    /// auto-panner). Unity runs `LateUpdate` after the frame's `FixedUpdate`s (the ticks) and before the picture is drawn, so the camera ends every frame on
    /// the position the target has in the picture. (The follow used to run BEFORE the frame's ticks: on every frame that ran a tick the target was drawn one
    /// tick's movement off the centre and on the frames without one exactly on it, which showed as a vibration of the locked bibite, the tester's "vibrates
    /// when you lock onto a bibite".)
    pub(super) fn follow_target_camera(&mut self) {
        if !self.follow_selected || self.zoom_target.is_some() {
            return;
        }
        let target = self
            .selected
            .and_then(|id| self.world.bibites.motion(id).map(|motion| motion.pos))
            .or_else(|| {
                self.selected_egg
                    .and_then(|id| self.world.eggs.get(id).map(|egg| egg.pos))
            })
            .or_else(|| {
                self.selected_tool_id()
                    .and_then(|id| self.world.tools.get(id))
                    .map(|tool| tool.base().pos)
            })
            .or_else(|| {
                self.selected_zone
                    .and_then(|index| self.world.zones.zones.get(index))
                    .map(|zone| zone.pos)
            })
            .or_else(|| self.selected_autopan.then_some(self.autopan.pos));
        match target {
            Some(pos) => {
                self.camera.center = pos;
                self.view_mode = ViewMode::Manual;
            }
            None => self.follow_selected = false,
        }
    }

    /// `AchievementManager.Trigger(id)`: unlocks an achievement that is not unlocked yet and shows its popup.
    pub fn trigger_achievement(&mut self, id: &str) {
        // The popup is the notice; `last_action` is the action's own text.
        self.achievements.trigger(id);
    }

    /// One frame of the achievements: the popup's life (real time, also while paused; the pointer on it keeps it) and, while the game
    /// runs, what `TimeKeeper.Update` checks (a minute below 1.5 frames a second, 168 hours of simulated time) and what the bibites'
    /// own updates check (a day of age, 100 children, a newborn with 100 hidden nodes: looked at once a second here).
    pub(crate) fn achievements_frame(&mut self, real_dt: f32, running: bool) {
        let scale = crate::ui::UiFrame::scaler(self.camera.screen.x, self.camera.screen.y);
        let (x, y) = (self.cursor.x / scale, self.cursor.y / scale);
        let hovered = self.achievements.shown_at.get().is_some_and(|rect| {
            x >= rect[0] && x < rect[0] + rect[2] && y >= rect[1] && y < rect[1] + rect[3]
        });
        self.achievements.tick(real_dt, hovered);
        if !running {
            return;
        }
        // `TimeKeeper.Update`: `timeScale > 0 && fps < 1.5 && !firstUpdate` counts real time; any other frame starts over.
        if self.time_keeper.fps() < 1.5 && !self.time_keeper.first_update() {
            self.achievements.seconds_below_one_fps += real_dt;
            self.achievements.frames_below_one_fps += 1;
            if self.achievements.seconds_below_one_fps >= 60.0
                && self.achievements.frames_below_one_fps > 10
            {
                self.trigger_achievement("ACH_SIM_1FPS");
            }
        } else {
            self.achievements.seconds_below_one_fps = 0.0;
            self.achievements.frames_below_one_fps = 0;
        }
        if !self.achievements.triggered_seven_days {
            let hours = crate::time_keeper::parse_time(self.simulated_time())[0];
            if (168..170).contains(&hours) {
                self.achievements.triggered_seven_days = true;
                self.trigger_achievement("ACH_SIM_7DAYS");
            }
        }
        if self.world_away {
            return;
        }
        self.achievements.scan_timer += real_dt;
        if self.achievements.scan_timer < 1.0 {
            return;
        }
        self.achievements.scan_timer = 0.0;
        // `take_einstein_births` drains a counter, so it is read on every scan; the walk over the records is only for what is still locked.
        let want_elder = !self.achievements.is_unlocked("ACH_BIBITE_1DAY");
        let want_matriarch = !self.achievements.is_unlocked("ACH_BIBITE_100CHILDREN");
        if self.world.take_einstein_births() > 0 {
            self.trigger_achievement("ACH_BIBITE_EINSTEIN");
        }
        if !want_elder && !want_matriarch {
            return;
        }
        // `InternalClock`: `timeAlive` of a living bibite past 86 400 s; `BibiteEggLayingOrgan`: 100 children.
        let (mut elder, mut matriarch) = (false, false);
        for (_, record) in self.world.bibites.iter() {
            if record.body.dead {
                continue;
            }
            elder |= want_elder && record.clock.time_alive >= 86_400.0;
            matriarch |= want_matriarch && record.children.len() >= 100;
            if elder == want_elder && matriarch == want_matriarch {
                break;
            }
        }
        if elder {
            self.trigger_achievement("ACH_BIBITE_1DAY");
        }
        if matriarch {
            self.trigger_achievement("ACH_BIBITE_100CHILDREN");
        }
    }

    /// What `BibiteEditorPanel.SaveTemplate` triggers after a save with a change: the first one, and with the hundredth (`savedBibiteCount.Trigger()
    /// > 100`) the second.
    pub(crate) fn editor_saved_achievements(&mut self) {
        self.trigger_achievement("ACH_BIBITE_EDITOR");
        let count = self.achievements.count("BibiteEditorSaved");
        if count > 100 {
            self.trigger_achievement("ACH_BIBITE_EDITOR_100");
        }
    }

    /// What a challenge's result earns (`ChallengesProgress.TrySetHighScoreOfChallenge`: an achievement for every star attained).
    pub(crate) fn challenge_stars_achievements(&mut self, challenge: &str, stars: u8) {
        for level in 1..=stars.min(3) {
            self.trigger_achievement(&crate::achievements::challenge_id(challenge, level));
        }
    }

    /// What a tick that took `elapsed` counts as in the frame pacing (tests may give every tick a model cost).
    pub(super) fn tick_seconds(&self, elapsed: std::time::Duration) -> f64 {
        #[cfg(test)]
        if let Some(model) = self.model_tick_secs {
            return model;
        }
        elapsed.as_secs_f64()
    }

    /// Refreshes overlay data without advancing the simulation (used after a
    /// single-step and before a screenshot).
    pub fn refresh_overlay(&mut self, dt: f32) {
        self.join_overlapped_ticks();
        self.hud_timer += dt;
        self.hud = HudInfo::collect(&mut self.world);
        self.selection = self.collect_selection();
        self.sync_inspector_brain();
    }

    /// The inspector snapshot of the current bibite or egg target (`None` without one).
    pub(super) fn collect_selection(&self) -> Option<SelectionPanel> {
        match (self.selected, self.selected_egg) {
            (Some(id), _) => SelectionPanel::collect(&self.world, id),
            (None, Some(egg)) => SelectionPanel::collect_egg(&self.world, egg),
            (None, None) => None,
        }
    }

    /// Rebuilds the display list from the current world/camera state.
    /// Advances the render-only tails exactly once per simulated world tick.
    pub(super) fn step_tails(&mut self) {
        let dt = self.world.settings.fixed_dt();
        let world = &self.world;
        let states = &mut self.tail_states;
        states.retain(|id, _| world.bibites.get(*id).is_some());
        for (id, record, motion) in world.bibites.iter_with_motion() {
            let up = Vec2::Y.rotate(motion.rot);
            let d1 = record.body.geometry.d1_size;
            let state = states
                .entry(id)
                .or_insert_with(|| TailState::new(motion.pos, up, d1));
            state.step(motion.pos, up, d1, dt);
            // `BibiteBody.Hurting` / `CorpseUpdate` / `Update`: a hit that took `dmg` of `health` sets the flash to `min(2 dmg / health, 1)` (it
            // only ever goes up), a corpse flashes by how little of it is left, and the flash falls by 2 a second.
            let health = record.body.health.amount;
            if state.last_health > 0.0 && health < state.last_health {
                let taken = state.last_health - health;
                state.hurt = state.hurt.max((2.0 * taken / state.last_health).min(1.0));
            }
            state.last_health = health;
            if record.body.dead {
                state.hurt = state
                    .hurt
                    .max((1.0 - record.body.health_ratio()).clamp(0.0, 1.0).powi(8));
            }
            state.hurt = (state.hurt - dt / 0.5).max(0.0);
        }
    }

    pub fn rebuild_scene(&mut self) {
        self.join_overlapped_ticks();
        if self.panels.is_open(crate::ui::PanelKind::Lineage) {
            self.sync_lineage_canvas();
        }
        if self.world_away {
            // The simulation thread builds it (see `drawn_scene`).
            return;
        }
        self.scene.tool_view = self.tool_view();
        let options = self.draw_options();
        build_scene(
            &mut self.scene,
            &self.world,
            &self.camera,
            self.selected,
            &options,
            self.assets.as_ref(),
            Some(&self.tail_states),
        );
    }

    /// The overlay switches the scene is built with: the view switches of `scene_options` and the "Show Targets" one (`show_targets`).
    pub(super) fn draw_options(&self) -> SceneOptions {
        SceneOptions {
            targets: self.show_targets,
            pheromone_strength: self.prefs.pheromone_opacity,
            ..self.scene_options
        }
    }

    /// Renders the current frame with the software rasteriser and writes a PNG.
    ///
    /// Used by the `F12` screenshot hotkey (window mode) and by the CLI
    /// `--screenshot` path. When `path` is `None` the file is
    /// `target/viewer-<unix-seconds>.png`. Returns the written path.
    #[allow(dead_code)]
    pub fn save_screenshot(&mut self, path: Option<&Path>) -> Result<PathBuf, String> {
        let width = self.camera.screen.x.round().max(1.0) as u32;
        let height = self.camera.screen.y.round().max(1.0) as u32;
        let path = path.map(Path::to_path_buf).unwrap_or_else(|| {
            let seconds = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            PathBuf::from("target").join(format!("viewer-{seconds}.png"))
        });
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        }
        self.rebuild_scene();
        let atlases: &[crate::assets::Atlas] = self
            .assets
            .as_ref()
            .map_or(&[], |assets| assets.atlases.as_slice());
        let image = render_scene(&self.scene, &self.camera, width, height, 2, atlases);
        image
            .write_png(&path)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        Ok(path)
    }

    /// Simulation time in seconds.
    #[must_use]
    pub fn simulated_time(&self) -> f64 {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => snapshot.sim_time,
            _ => self.world.simulated_time(),
        }
    }

    /// Current simulation tick number (world clock).
    #[must_use]
    pub fn world_tick(&self) -> u64 {
        match (&self.snapshot, self.world_away()) {
            (Some(snapshot), true) => snapshot.tick,
            _ => self.world.clock.tick(),
        }
    }
}
