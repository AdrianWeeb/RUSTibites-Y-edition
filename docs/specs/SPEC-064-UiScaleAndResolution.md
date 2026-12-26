# SPEC-064 — UiScaleAndResolution

- **Status:** cerrada (drafted and approved by the user on 2026-12-26)
- **Branch:** `fix/spec-064-ui-scale-and-resolution` (from `develop`)
- **Item:** — (user report on the alpha build `feea3ae`: UI Scale does nothing in the title menu and distorts the interface in a world; Screen Resolution does nothing)

## 1. Goal and scope

*UI Scale* and *Screen Resolution* take effect the moment they are picked, in the title menu and in a world, and at any scale every panel keeps its proportions and fills the canvas like the original game.

Causes, read in the code. Items 5 to 8 were also reproduced on 2026-12-26 with the user's exact build (window 1920 x 1057, UI Scale 0.75):

1. **UI Scale in the title menu.** The menu loop (`host/window.rs`) never hands the picked settings to `ui::set_ui_scale_settings`. `apply_user_settings` runs at start-up, when a world opens, and from the settings overlay inside a world. A pick in the title menu is saved and only shows once a world is loaded.
2. **Screen Resolution.** `UiFrame::scaler` ignores the picked factor while *Automatically Detect Screen Resolution* is on, which is the default. In the game (`UIScaler.cs`) the scale is always `ScreenResolutionFactor * UIScale`: automatic detection only writes the factor at start, when the toggle changes and when the window changes size, so a pick is applied at once even with detection on.
3. **Stretched save picture (Load Game).** `Preview Holder/preview` has an `AspectRatioFitter` (`HeightControlsWidth`, ratio 1) inside a `HorizontalLayoutGroup`. When `ui/ui_layout.rs` relayouts a taller canvas, the group gives the child its new height but keeps its old width, and never applies the fitter, so the square becomes a tall rectangle.
4. **Save Game panel cut short.** `save_panel::layout` takes the width of the canvas only; the height is the constant 990 of a 1080 canvas.

5. **Animator tab cut short.** `build_with_extras` (`panels/dyn_panel/layout.rs`) renames the panel from `/SimulationSettings` to `/AnimationsPanel` on that tab, to give its frame another border. The layout for a taller canvas looks rectangles up by path in the capture, finds none under the new name, and the panel keeps the height it has in a 1080 canvas. Reproduced: it ends near y 790 of 1057.
6. **Save Scenario off its place.** `emit_saver_form` (`ui/ui_runtime/mod.rs`) moves the click areas to the centre of the canvas, but the form drawn by `replay_replacement` stays where a 1920 x 1080 canvas has it. So the buttons do not answer where they are drawn: at 0.75 in a 1920 x 1057 window, 256 px to the right and 153 px down. It also happens at scale 1 in a 2560 x 1080 window (320 px). The test that should catch it (`the_scenario_saver_answers_clicks_where_its_form_is_drawn_in_any_window`) needs a save from `testdata/` and is skipped without it.
7. **"Sim Size" past its panel (Load Game), and**
8. **simulation time cut in the HUD** share one cause, and it is not the scale: both also happen at 1920 x 1080 and scale 1. The boxes take their width from their text in the game (`HorizontalLayoutGroup` and `ContentSizeFitter`), but the viewer keeps the width of the captured text ("0u", "Time: 00:00:20"). A longer value ("15.000 ku", or a world past 999 hours) runs out of its box.

**Out of scope:**
- The dense green dots that cover the simulation square when zoomed out: SPEC-068.
- The empty lower half of *Egg Organ Details*, until it is compared with the game.
- The Brain tab of the Bibite Editor keeps its fixed 1080 canvas (limit noted in SPEC-043).

## 2. Contracts

- **D1 (applied when picked):** changing UI Scale, Screen Resolution or the automatic toggle in the title menu changes the scale on the next frame. The menu is painted again, and clicks land on what is drawn.
- **D2 (Screen Resolution wins when picked):** picking a Screen Resolution applies it at once and switches *Automatically Detect Screen Resolution* off, so that the pick lasts. **Small deviation:** the game leaves the toggle on, and the next resize of the window discards the pick. Switching the toggle back on returns to the window's own factor.
- **D3 (aspect inside layout groups):** a child of a layout group with an `AspectRatioFitter` keeps its ratio when its controlled side changes, and stays aligned in the group.
- **D4 (canvas height):** the Save Game panel uses the canvas's height as well as its width. Drawing, clicks, list, scrollbar and wheel share the one layout.
- **D5 (Animator tab):** the panel is laid out under its captured path on every tab, and ends where the other tabs end. Its own border stays.
- **D6 (Save Scenario):** the form is centred in the canvas at any window size and scale, in a world and in the title's scenario editor, and drawing and clicks share one offset.
- **D7 (boxes that follow their text):** the time panel of the HUD and the "Sim Size" line are sized by the text they show. The time panel grows to the left, like the row it belongs to; "Sim Size" ends at the right edge of its column. The rest of the live texts of the Load card and of the top-right row follow the same rule.
- **D8 (nothing else moves at the default):** at 1920 x 1080 and scale 1 every frame is identical to today's, except the texts of D7 that do not fit.

## 3. Tests

Synthetic, without `testdata/` or extracted art, written first:

- **A (D1):** a pick of UI Scale in a title menu state changes the scale used by the next frame, with no world opened.
- **B (D2):** with detection on, picking each Screen Resolution gives that factor and turns the toggle off; turning it on again gives `min(h / 1080, w / 1920)`.
- **C (D3):** a square `HeightControlsWidth` child of a horizontal group stays square and centred on a taller, a shorter and a wider canvas.
- **D (D4):** at scales 0.5, 0.75, 1 and 1.25 the Save Game columns end one margin above the bottom of the canvas, and a click in the middle of each drawn control returns its action.
- **E (fails today, D5):** at scale 0.75 in a 1920 x 1057 window, the panel of the Animator tab has the rectangle of the Simulation tab.
- **F (fails today, D6):** at scales 0.5, 0.75 and 1.25, the form's own frame is centred in the canvas and each click area lies on the control drawn for it. It replaces the test that is skipped without `testdata/`.
- **G (fails today, D7):** with "Time: 1023:11:21" and with "15.000 ku", at scales 0.75 and 1, the text ends inside its box.
- **H (D8):** the layouts at 1920 x 1080 and scale 1 equal the present numbers.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Settings applied when picked, title menu and Screen Resolution (D1, D2; tests A, B) | `63fecf2` |
| 2 | Aspect inside layout groups and height of the Save Game panel (D3, D4; tests C, D, H) | `c041c18` |
| 3 | Animator tab, Save Scenario and boxes that follow their text (D5, D6, D7; tests E, F, G) | `4334a0e` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0 (on `4334a0e`; only documents changed after it)
- [x] `AGENTS.md` invariants audited
- [x] D2 in `docs/DEVIATIONS.md` (D35); `docs/CHANGELOG.md` updated (`docs/PARITY_REMAINING.md` does not apply)
- [x] The reported screens looked at at UI Scale 0.75 in 1920 x 1057: the title menu's Settings and Load Game and the HUD of a long world in the window of the exported build; Save Game, the Animator tab and Save Scenario in pictures rendered by the same code, not in the window
- [x] Status `cerrada` in `docs/specs/README.md` (the focus line is left as it was: the user has an uncommitted edit on it)

## 6. Log

Stage hashes and audit notes.

- 2026-12-26: tests A to G were seen to fail for the stated cause before each change. H is covered by the pinned numbers (`the_layout_is_the_prefabs_at_full_hd`, `nothing_moves_at_the_captures_own_canvas`, `a_time_that_fits_leaves_the_time_panel_where_the_capture_has_it`) and by a comparison of 51 screens, texts and click areas, at 1920 x 1080 and scale 1 before and after: stages 1 and 2 change nothing. That comparison runs without the fonts, whose estimate is wider than the real text, so in stage 3 it moves the time panel; with the real fonts the panel stays where it was.
- 2026-12-26: `the_gears_of_show_grid_and_...` failed on this machine without any change: it read *Show Texture* from the installed game's own preferences. Its fixture sets the value now (`c735926`).
- 2026-12-26: a 4K factor in a small window (1920 x 1057, 1366 x 768, 1280 x 720) leaves the interface huge, but the toggle, the list and *Back* can still be reached by scrolling. No limit was added; a test pins it.
- 2026-12-26: stage 3, D7. A line of the Load card whose texts do not fit takes the room from its flexible label. When there is none left (scale 1.25) the whole line takes a smaller font. The game's texts do the same: the capture holds lines of 25 shrunk to 16.75. The amount was not compared with the game.
- 2026-12-26: test F runs in a world and in the title's scenario editor, at the three scales and in five more windows. It replaces the test that was skipped without `testdata/`.
- 2026-12-26: invariants audited: only `crates/bibites-view/src/` changes (one new file, `ui/ui_runtime/live_boxes.rs`, inside its folder), the largest file touched has 3435 lines, and the simulation is untouched.
