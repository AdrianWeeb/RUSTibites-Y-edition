//! Lost button releases (SPEC-012, D2).
//!
//! Macroquad has no mouse capture: when the left button is let go outside the window no release event arrives, so
//! `is_mouse_button_down` stays true and a held slider keeps following the pointer. The only thing the window can see
//! is a new press while the button still counts as held. [`ButtonGuard`] spots it and hands the app one frame with the
//! button up (every held drag lets go without moving), then the press itself on the next frame.

use crate::app::FrameInput;

/// Tracks whether the left button counts as held and filters the frames the window reads.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ButtonGuard {
    held: bool,
    pending_press: bool,
}

impl ButtonGuard {
    /// The frame to route: a press that arrives while the button is still held is a lost release, so the held drags are
    /// let go first (a frame with the button up) and the press is delivered on the next frame.
    pub(crate) fn filter(&mut self, mut input: FrameInput) -> FrameInput {
        if self.pending_press {
            self.pending_press = false;
            // The deferred press, with whatever the button does now.
            input.primary_pressed = true;
            input.primary_down = true;
            // A release that came in the meantime still counts.
            self.held = !input.primary_released;
            return input;
        }
        if input.primary_pressed && self.held {
            self.pending_press = true;
            self.held = false;
            input.primary_pressed = false;
            input.primary_down = false;
            input.primary_released = false;
            return input;
        }
        if input.primary_pressed {
            self.held = true;
        }
        if input.primary_released || !input.primary_down {
            self.held = false;
        }
        input
    }
}
