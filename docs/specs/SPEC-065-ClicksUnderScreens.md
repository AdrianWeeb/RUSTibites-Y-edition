# SPEC-065 — ClicksUnderScreens

- **Status:** cerrada (drafted and approved by the user on 2026-12-26)
- **Branch:** `fix/spec-065-clicks-under-screens` (from `develop`)
- **Item:** — (user report on the alpha build `feea3ae`: with Settings open in the title menu, a click where *Load Game* would be opens the load menu; "if it happens in the main menu, it must happen in others")

## 1. Goal and scope

What a screen covers does not answer clicks, in any screen of the title menu or of a world.

**Cause.** The captures of five screens still hold the title's nine buttons (`UI/WelcomeScreen/Main Holder/ButtonsPanel/...`) as active nodes. `menu_hit_action` (`ui/ui_runtime/menu_panels.rs`) wires them to `MenuCommand::MainButton`. The screen on top is only a picture and stops no click. In the game its background is an `Image` that receives the pointer.

**Audit of 2026-12-26** (a probe in a throwaway copy built each screen at 1920 x 1080 and asked what a click does at the centre of each title button):

| Screen | Title buttons that still answer |
|---|---|
| Library, Achievements, Credits | the nine, *Quit* included |
| Additional Tools | eight (a link covers *Library*) |
| Settings (its three pages tried) | *Library*, *Achievements*, *Additional Tools*, *Credits*, *Quit* at their centre; the others in the part the tabs leave free |
| New Game, Load Game, Scenario Editor | none |

In a world the same probe found no button that answers under something opaque and no panel that lets a click through. It covered the pause menu, Save Game, the four inspector tabs, the Expanded Brain View, the save dialog, the five settings tabs, a confirmation, Lineage, Graphs and Information. The warning and error popups block the whole screen (read in the code). Not covered: the Species panels, the placers, the tower panels, the Bibite Editor and the dropdown lists. Test C covers them.

**Out of scope:** the Patreon button, which stays visible beside Additional Tools and Credits and keeps working.

## 2. Contracts

- **D1 (title menu):** in Settings, Library, Achievements, Additional Tools and Credits, no point of the window returns a `MainButton` action, at any window size and UI scale.
- **D2 (general rule):** a screen or panel that covers something takes the clicks that fall on it. A click on an empty part of the panel does nothing.
- **D3 (nothing lost):** every visible control keeps its action and its place.
- **D4 (the rest):** a case that test C finds in the screens not covered yet is fixed here and noted in the log.

## 3. Tests

Synthetic, written first:

- **A (fails today, D1):** the five screens over a title with its buttons: a grid of clicks over the window gives no `MainButton`, at scales 0.5, 0.75, 1 and 1.25.
- **B (D3):** the controls of the five screens still give their actions, the close button and the Settings tabs included.
- **C (D2, D4):** the probe of the audit becomes a permanent test. For every screen and panel that can be opened, no control answers under an opaque picture drawn after it, and no opaque panel lets a click through to the world.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | The five screens of the title menu (D1, D3; tests A, B) | `5cd836c` |
| 2 | Permanent audit of every screen, and what it finds (D2, D4; test C) | `6888b53` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/CHANGELOG.md` updated (`docs/PARITY_REMAINING.md` does not apply)
- [x] Status `cerrada` and focus rotated in `docs/specs/README.md`

## 6. Log

Closed on 2026-12-26. Stage 1 `5cd836c`, stage 2 `6888b53`; `scripts\check.ps1` exit 0 after each.

- Test A failed before the fix with the nine `MainButton` actions in Settings. `menu_hit_action` now maps nothing under `ButtonsPanel` on those five screens.
- D4: test C found nothing in the Species panel (four tabs), the two placers, the tower panels, the Bibite Editor, the dropdown lists, the toolbar submenus, the multi-selection panel and the scenario saver. A temporary run with the extracted art found nothing either.
- Test C counts a rectangle or nine-slice as opaque from alpha 201 (panels are drawn from 225, the veils stop at 170). Verified by removing the tower panel's click blocker: the test fails.
- Limit of test C: it runs without the extracted art, so a background that is only a plain image is not seen. Title-menu dropdown lists need the fonts and are not built; they share `dropdown::emit` with the world's, which the test covers.
- `MenuCommand::MainButton` is no longer built by any screen; the variant stays, so that test A can name it.
