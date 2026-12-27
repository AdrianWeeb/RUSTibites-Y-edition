# SPEC-057 — ForeignCursorClip

- **Status:** cerrada (approved by the user on 2026-12-20)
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
| 1 | Vendor miniquad 0.4.11 verbatim + `[patch]` (commit a); test of D2, then `cursor_clip_action` and its use in `set_cursor_grab` / `WM_SIZE` / `WM_MOVE`, plus `scripts/cursor_clip_watch.ps1` (commit b) | `2d5e210`, `69deb5f`, `a298094` |

## 5. Closing criteria

- [x] Tests of section 3 green
- [x] `scripts\check.ps1` exit 0
- [x] `AGENTS.md` invariants audited
- [x] `docs/CHANGELOG.md` updated (`PARITY_REMAINING.md` does not apply: viewer windowing)
- [x] Status `cerrada` in this spec and in `docs/specs/README.md`

## 6. Log

- Stage 1a `2d5e210`: miniquad 0.4.11 vendored verbatim (vcs sha1 `4f13d4a`) into `third_party/miniquad`, minus the generated `Cargo.lock`/`.cargo-ok`, plus `rustfmt.toml`; workspace `exclude = ["third_party"]` and `[patch.crates-io]`. `Cargo.lock` only loses the registry `source`/`checksum` of `miniquad`.
- Stage 1b `69deb5f`: `cursor_clip_action` + `CursorClipAction` in `miniquad::window`; `set_cursor_grab`, `WM_SIZE` and `WM_MOVE` follow it (`has_focus` = `GetForegroundWindow() == wnd`). Test `crates/bibites-view/tests/cursor_clip.rs` failed to compile before the patch (unresolved import) and passes after (3 tests, 8 cases).
- Live check (watcher of section 3, 6-8 s): `rustibites-view` (perf build of `69deb5f`) behind Notepad 2 resets, against about 240 before. The patched minimal macroquad app: 0. With `rustibites-view` itself in front the check is NOT conclusive: the first run counted 241 resets, and a Unity game the user had open was then found to fight the watcher on its own (177 and 90 resets with no RUSTibites running); the later 0 was measured with that game, not RUSTibites, in the foreground. The code makes no clip call in that state (`(false, false, _)` is `Keep`, covered by the test); the manual check of section 3 is still to be done by the user.
- Invariants: no new file under `crates/*/src/`; the only production change is in the vendored crate (viewer windowing, no simulation code), so Faithful and `state_fingerprint` are untouched. `PARITY_REMAINING.md` does not apply.
- Gate: `scripts\check.ps1` exit 0 on `a298094` (the worktree needed the git-ignored UI assets linked or copied from the main checkout; without them three `saver_form` tests fail).
- Follow-up (not done): report the per-frame `set_cursor_grab` / unconditional `ClipCursor(NULL)` upstream to macroquad and miniquad; when a release fixes it, the vendored copy can go.
