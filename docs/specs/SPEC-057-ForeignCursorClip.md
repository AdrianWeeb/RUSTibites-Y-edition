# SPEC-057 — ForeignCursorClip

- **Status:** en curso (approved by the user on 2026-12-20)
- **Branch:** `claude/spec-057-foreign-cursor-clip-af81c2`
- **Item:** — (tester report, GitHub issue #5 "Windowed applications cannot capture mouse while RUSTibites is open")

## 1. Goal and scope

While RUSTibites is open, even in the background, other windowed games must be able to confine the cursor to their window (Unity's `CursorLockMode.Confined`, any Win32 `ClipCursor` user). Today they cannot: the cursor escapes their window.

### Root cause

`macroquad 0.4.16`, `Stage::update` (`src/lib.rs`, run once per frame) calls `miniquad::window::set_cursor_grab(get_context().cursor_grabbed)` unconditionally ("Unless called every frame, cursor will not remain grabbed"). RUSTibites never grabs, so this is `set_cursor_grab(false)` every frame. `miniquad 0.4.11`, Windows backend (`src/native/windows.rs`, `WindowsDisplay::set_cursor_grab`) turns `false` into `ClipCursor(NULL)` every time, without checking whether the state changed or whether our window has focus. The cursor clip rectangle is one global resource for the whole desktop, so every frame of RUSTibites (about every 16-30 ms) releases the clip that the focused game set.

Evidence gathered while diagnosing (2026-12-20, this machine, a watcher that sets `ClipCursor` to a rectangle and polls `GetClipCursor` every 20 ms for 8-10 s):

| Running beside the watcher | Clip resets |
|---|---|
| nothing | 0 |
| `rustibites-view.exe` (release), windowed, in front | 242 |
| `rustibites-view.exe`, windowed, behind Notepad (no focus) | 240 |
| a minimal macroquad 0.4.16 app (`clear_background` + `next_frame`), behind Notepad | 251 |
| same minimal app, miniquad without raw-input registration | 249 |
| same minimal app, miniquad without `SwapBuffers` | 256 |
| same minimal app, miniquad message loop only (no `update`/`draw`) | 0 |

So the cause is in macroquad's per-frame `update`, which is the `set_cursor_grab(false)` call; RUSTibites' own code never touches the clip (no `ClipCursor`, `set_cursor_grab` or `show_mouse` call in `crates/`), and the raw-input registration, the GL swap and the console window of `Play.bat` are not involved. The tester's guess (the cmd window) is a coincidence: `Play.bat` keeps its console open while the game runs.

**Out of scope:** cursor grabbing for RUSTibites itself (it never grabs); reporting the bug upstream to macroquad/miniquad (a follow-up the user may choose); the `Play.bat` console window staying open (harmless here).

## 2. Contracts

- **D1 (where):** the fix goes in miniquad's Windows backend, not in macroquad: that is where the global side effect happens, and the change is a few lines. miniquad 0.4.11 is vendored unchanged into `third_party/miniquad/` (licenses kept, MIT/Apache-2.0) and wired with `[patch.crates-io] miniquad = { path = "third_party/miniquad" }` in the workspace `Cargo.toml`; `Cargo.lock` follows. The vendored crate is kept out of the workspace with `exclude = ["third_party"]` (no clippy on it) and carries a `rustfmt.toml` with `disable_all_formatting = true`, so `cargo fmt --all` leaves it as upstream wrote it. The first commit of the stage is the verbatim copy, the second the patch, so the diff against upstream reads on its own.
- **D2 (rule):** a pure, platform-neutral function decides what to do with the clip, `miniquad::window::cursor_clip_action(was_grabbed: bool, grab: bool, focused: bool) -> CursorClipAction` with `CursorClipAction::{Keep, Release, Confine}`:
  - `grab == false`: `Release` only when `was_grabbed` (once, on the change); otherwise `Keep` (no call at all).
  - `grab == true`: `Confine` when `focused`; otherwise `Keep` (a window without focus never writes the global clip; Windows already clears it on focus change).
- **D3 (use):** `WindowsDisplay::set_cursor_grab` and the `WM_SIZE` / `WM_MOVE` re-clip apply that rule, `focused` being `GetForegroundWindow() == wnd`. Behaviour for an app that does grab and is focused is unchanged (still re-clipped every frame and on move/resize).
- Faithful simulation untouched (viewer windowing only); no bit-exact fingerprint changes.

## 3. Tests

- `bibites-view` test (synthetic): the full truth table of `cursor_clip_action` (8 cases). It is written first against the D2 table. It also guards the patch: if `[patch.crates-io]` is dropped, `cursor_clip_action` no longer exists and the test stops compiling. In particular: `(false, false, true)` and `(false, false, false)` → `Keep`, which is the per-frame call macroquad makes.
- Existing suites unchanged.
- **Manual check (not a closing requirement):**
  1. Open RUSTibites (windowed or fullscreen, title screen or a running world), then open a game that confines the cursor in windowed mode (the tester used Message From Deep Space and Blue Prince; any Unity game with a confined cursor works). Click into the game and push the mouse hard against each edge: the cursor must stay inside the game's window. Before the fix it escapes.
  2. Optional, without a game: `powershell -ExecutionPolicy Bypass -File scripts\cursor_clip_watch.ps1` (new, the watcher used for the diagnosis) with RUSTibites open in the background prints `resets=0` after the fix (about 240 before).

## 4. Stages

| Stage | Description | Commit |
|---|---|---|
| 1 | Vendor miniquad 0.4.11 verbatim + `[patch]` (commit a); test of D2, then `cursor_clip_action` and its use in `set_cursor_grab` / `WM_SIZE` / `WM_MOVE`, plus `scripts/cursor_clip_watch.ps1` (commit b) | — |

## 5. Closing criteria

- [ ] Tests of section 3 green
- [ ] `scripts\check.ps1` exit 0
- [ ] `AGENTS.md` invariants audited
- [ ] `docs/CHANGELOG.md` updated (`PARITY_REMAINING.md` does not apply: viewer windowing)
- [ ] Status `cerrada` in this spec and in `docs/specs/README.md`

## 6. Log

Stage hashes and audit notes.
