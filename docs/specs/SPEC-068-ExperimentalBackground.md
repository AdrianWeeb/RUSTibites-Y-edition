# SPEC-068 — ExperimentalBackground

- **Status:** cerrada (drafted, approved and closed on 2026-12-26)
- **Branch:** `fix/spec-068-experimental-background` (from `develop`)
- **Item:** — (user report on the alpha build `feea3ae`: the experimental background "has nothing to do with the original game's"; upstream issue #8 shows the same background, but its title asks for the effect on the fertility zones, and nothing in `Here/` does that)

## 1. Goal and scope

The experimental background looks like the original game's: the same cells, of the same size, density and drift, over the whole view.

**Causes, established on 2026-12-26:**

1. **The window does not run the game's program.** `BACKGROUND_FRAGMENT_SHADER` (`render/gpu.rs`) is a hand-written imitation: it paints filled dots at the centre of each cell, uses the four parallax amounts (100, 200, 500, 1000) as if they were animation speeds, and does not move with the camera at all. The game draws the thin borders between cells, in layers that slide at different depths. This is what the user sees: a carpet of green dots.
2. **The headless picture does run the game's program, with its numbers in the wrong slots.** `background_cells` feeds `bg_pixel` (`render/internals_shaders/world.rs`), but guessed the order of its constants. The real order was read from the shader in the installed game (`Shader Graphs/background`, `sharedassets2.assets`), and the program confirms it: for each cell layer it multiplies thickness by smoothness and position by density at exactly those slots.

   | Slot of `cb1` | Port today | Real meaning | Right values |
   |---|---|---|---|
   | 7 | 1.49, 1.75, 1.87, 2.0 | smooth 2, 3, 4; density 1 | 1.75, 1.87, 2.0, 0.02 |
   | 8 | 0.02, 0.015, 0.01, 0.0075 | size 1; density 3, 4; thickness 1 | 0.8, 0.01, 0.0075, 0.2 |
   | 9 | 0.8, 0.8, 0.8, 0.8 | parallax 1; size 3, 4; parallax 2 | 100, 0.8, 0.8, 200 |
   | 10 | 0.2, 0.2, 0.2, 0.3 | thickness 2, 3, 4; smooth 1 | 0.2, 0.2, 0.3, 1.49 |
   | 11 | 100, 200, 500, 1000 | speed 1; parallax 3, 4; density 2 | 0.1, 500, 1000, 0.015 |
   | 12 | 0.1, 0.05, 1, 0 | speed 2; size 2; show texture | 0.05, 0.8, 1, 0 |

   So the first layer uses 2.0 where its density is 0.02, a hundred times too dense. It is also why screenshots and window do not match.
3. **It is cut to the simulation square.** The viewer draws it between the bounds of the world. In the game the background is a sprite 500000 units wide that covers the whole view.
4. **The Red Death bloom has the second fault.** `red_bloom_cells` and the constants of its window shader were fitted by eye, in another order than the real one (`Shader Graphs/algeaBloom`). Right values, from `redAlgaeMat`: slot 3 `0.87, 1.26, 1.6, 0.01`; 4 `0.4, 0.0075, 0.01, 0.3`; 5 `-10, 0.2, 0.6, 10`; 6 `0.2, 0.2, 0.5, 1.31`; 7 `0.25, 50, 100, 0.01`; 8 `0.15, 0.2, fill, 16`; 9 `1, 10`.

The shader's own names also confirm the three globals that deviation D27 lists as estimates: `cb0[19]` is `_TimeParameters`, `cb0[21]` `_WorldSpaceCameraPos` and `cb0[25]` `unity_OrthoParams`.

**Out of scope:** the grid, the zones and the shade; the background settings and their colours.

## 2. Contracts

- **D1 (the game's program in the window):** the window shader is a translation of the game's program, like the one the bloom already has, and replaces the imitation. Window and headless picture receive the values of `backgroundMat.json` in the real order from one table, with each slot named in the code.
- **D2 (coverage):** the background covers the whole view, under the grid, the zones and the shade.
- **D3 (bloom):** the same for the Red Death bloom with `redAlgaeMat`. The radius of its ring does not change.
- **D4 (cost):** the program runs on the graphics card. If the material does not compile there, the window falls back to the software picture it already has, not to the imitation.
- **D5 (records):** D27 is rewritten in `docs/DEVIATIONS.md`: the globals are no longer estimates. Golden tests that pin the wrong pictures are regenerated, and the log says why.
- **D6 (only pixels):** the simulation does not change.

## 3. Tests

- **A (fails today, D1, D3):** each slot of both tables equals the named property of the committed material.
- **B (fails today, D1):** the spacing of the cells of the first layer matches its density of 0.02, not 2.0.
- **C (fails today, D2):** with the view centred outside the simulation square, the background still has cells.
- **D (fails today, D1):** window and headless constants come from the same table, and the text of the window shader holds the game's four parallax layers. The two pictures are compared by eye in the exported build, because the test machine has no window.
- **E (D5):** the golden of `the_background_program_golden_with_the_camera_fixed`, regenerated.

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Constants and coverage in the headless picture (D1, D2, D5; tests A, B, C, E) | `06b5f95` |
| 2 | The game's program in the window (D1, D4; test D) | `6b35da3` |
| 3 | Red Death bloom (D3; test A) | `cd259df` |

## 5. Closing criteria

- [x] Synthetic tests of section 3 green
- [x] `scripts\check.ps1` exit 0 (on `cd259df`; only documents changed after it)
- [x] `AGENTS.md` invariants audited
- [x] `docs/DEVIATIONS.md` and `docs/CHANGELOG.md` updated (`docs/PARITY_REMAINING.md` if it lists the item)
- [x] The background near, far and outside the square in the exported build: accepted by the user on 2026-12-26 without comments on the picture
- [x] Status `cerrada` in `docs/specs/README.md` (the focus line is left as it was: the user has an uncommitted edit on it)

## 6. Log

Stage hashes and audit notes.

- 2026-12-26: the bloom's current values carry a comment that says they match pictures of the original game at several zooms. Those pictures are not in the repository. The real order wins because it comes from the game's file and from the program, but stage 3 compares both pictures before replacing it.
- 2026-12-26: tried in a throwaway copy, headless picture only. With the real order the four layers of cell borders appear; with today's order only two do, plus loose specks.
- 2026-12-26: the order of both materials was read again from the shaders' own tables (`UnityPerMaterial`) before touching the code. The six slots of the layers are the same in both programs, so one table (`render/cell_layers.rs`) feeds the four places: headless and window, background and bloom. The bloom's program really pairs `_Cell3Smooth` with `_Cell2Thickness` and `_Cell2Smooth` with `_Cell3Thickness`; the background's does not cross them.
- 2026-12-26: tests A, B, C and D were seen to fail for the stated cause before each change. Test B first passed by chance, because the wrong size and thickness left specks at a similar spacing; it now fixes those values and measures the density alone (3.7 units before; it now has to fall between 25 and 200, around the 50 of a cell).
- 2026-12-26: this machine does have a window, so the comparison of test D was measured and not only looked at. Window (`RUSTIBITES_SELF_SHOT`) against `--screenshot`, middle of the picture: background near, far and outside the square, no pixel differs by more than 8 levels of 256; bloom near, none; bloom from very far, 2.2 % of the pixels, with a mean difference of 0.4 levels. Both programs compile on the graphics card.
- 2026-12-26: bloom, old values against the real ones: same colours and same ring, but the old picture had rings of one size and the real one has large, medium and small rings at different depths.
- 2026-12-26: the headless background is evaluated once per output pixel (it was once per 2 x 2 block), so the thin borders match the window's.
- 2026-12-26: invariants audited: only `crates/bibites-view/src/render/` changes, no new flat files in `src/`, the largest file touched has 2783 lines, and the simulation is untouched. Not measured: the cost of a frame with the new program.
