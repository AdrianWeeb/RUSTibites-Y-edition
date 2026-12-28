# SPEC-079 — ScenarioSaverForm

- **Status:** cerrada (the user asked for the fix, the build and the PR on 2026-12-28)
- **Branch:** `fix/spec-079-scenario-saver-form` (from `develop`)
- **Item:** — (tester report of 2026-12-28: "scenario saving doesn't work - clicking on the save button does nothing"; the user added a picture of the original form)

## 1. Goal and scope

Saving a scenario works from the button that is drawn, a save that fails says so, and the form is laid out like the original's.

**Causes, established on 2026-12-28:**

1. **The click areas were off the form.** Up to the alpha of 2026-12-21 (`feea3ae`) the form answered up to 256 px from where it was drawn, at any UI Scale or window shape other than the default: the reported symptom. `SPEC-064` fixed it (`4334a0e`) and the alpha of 2026-12-26 has it. The tester's build is not known. On the present code a real press and release on Save wrote the scenario in 25 of 25 worlds, in four window shapes.
2. **A write that fails is silent.** `scenario_saver_write` only leaves the error in `last_action`, which the window does not show, so the button also "does nothing" then. The title's editor closes the form and leaves a status line.
3. **The buttons are swapped.** The capture's button row has `reverse_arrangement`: Cancel is on the left and Save on the right, 90 x 90, 20 from the edges and 10 under the panel. The port put Save on the left, 70 x 70 and apart from the panel. The refresh button is 35 x 35 at the top left of the picture, not 26 x 26 at the top right (`SPEC-047` D1 took a fallback because it looked for the rectangle in `Here/` and not in the capture).
4. **The Zones tab's Preview panel is drawn over the form** and takes its clicks when it was open.

**Out of scope:** "Upload new image" (stays hidden, `SPEC-016` D2); filling the form with the current scenario's name.

## 2. Contracts

- **D1 (layout):** the form follows the capture's layout groups, in a world and in the title's scenario editor. The warning under the name pushes the description down, and the form grows when it no longer fits, as in the original.
- **D2 (Save disabled):** a name that cannot be used draws Save with Unity's default `disabledColor` (200, 200, 200, 128), as the picture of the original shows.
- **D3 (errors):** a scenario that cannot be written raises the game's error popup with the reason, and the form stays open with what was typed.
- **D4 (order):** nothing of the settings panel is drawn over the form.

## 3. Tests

- **A (D1):** Cancel is left of Save, both 90 x 90 and 20 from the panel's edges; the refresh button is 35 x 35 at 7 from the top left of the frame; the geometry with the "official" warning is the one measured in the picture of the original.
- **B (D3):** with a scenarios folder that cannot be made, a click on Save raises the popup and keeps the form, in a world and in the title.
- **C (D4):** a press and release through the window's own routing, at several window shapes and with the Zones preview open, writes the file.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Layout, errors and order (D1 to D4; tests A, B, C) and close | the closing commit |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] The form looked at in the built program
- [x] `scripts\check.ps1` exit 0
- [x] Invariants of `AGENTS.md` audited
- [x] `docs/CHANGELOG.md` updated (`docs/PARITY_REMAINING.md`: no item)
- [x] Status `cerrada` in `docs/specs/README.md`

## 6. Log
- 2026-12-28: `scripts\check.ps1` exit 0, 2,270 tests passed. The form was looked at in pictures of 1536 x 864 rendered by the built program with the game's art, beside the picture of the original, not in the open window. The click was followed by tests through the window's own routing.
- `SPEC-047`'s test of the refresh button now asks for it inside the picture's frame, not inside the picture: the capture has it 7 px from the frame's corner and the picture starts at 10.
- Audit: no new files in `src/`, no `unsafe`, nothing of the simulation changed.
