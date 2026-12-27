//! SPEC-057: the global cursor clip is written only by a window that grabs and has focus.
//!
//! macroquad calls `set_cursor_grab(false)` every frame; upstream miniquad turned each call into a global
//! `ClipCursor(NULL)` on Windows, which freed the cursor of whatever game had focus (issue #5). The patched
//! miniquad (`third_party/miniquad`) decides with `cursor_clip_action`; if the `[patch.crates-io]` entry is
//! dropped, this file stops compiling.

use macroquad::miniquad::window::{CursorClipAction, cursor_clip_action};

#[test]
fn not_grabbing_never_touches_the_clip_after_the_first_release() {
    // The call macroquad makes every frame: no grab before, no grab now, with focus or without.
    assert_eq!(
        cursor_clip_action(false, false, true),
        CursorClipAction::Keep
    );
    assert_eq!(
        cursor_clip_action(false, false, false),
        CursorClipAction::Keep
    );
}

#[test]
fn ungrabbing_releases_once() {
    assert_eq!(
        cursor_clip_action(true, false, true),
        CursorClipAction::Release
    );
    assert_eq!(
        cursor_clip_action(true, false, false),
        CursorClipAction::Release
    );
}

#[test]
fn grabbing_confines_only_with_focus() {
    assert_eq!(
        cursor_clip_action(false, true, true),
        CursorClipAction::Confine
    );
    assert_eq!(
        cursor_clip_action(true, true, true),
        CursorClipAction::Confine
    );
    assert_eq!(
        cursor_clip_action(false, true, false),
        CursorClipAction::Keep
    );
    assert_eq!(
        cursor_clip_action(true, true, false),
        CursorClipAction::Keep
    );
}
