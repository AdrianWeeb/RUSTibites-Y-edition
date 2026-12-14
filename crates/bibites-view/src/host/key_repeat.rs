//! Key presses with the operating system's auto-repeat, for the keys that edit text.
//!
//! macroquad 0.4 only marks a key in `is_key_pressed` when the event is not a repeat, so holding Backspace deleted a single character. `TMP_InputField`
//! repeats while the key is held, at the rate the system sets. This module subscribes to the miniquad events (`utils::register_input_subscriber`) and
//! answers "did this key go down this frame, counting the system's repeats?" for Backspace, Delete, the arrows, Home and End.

use std::cell::RefCell;
use std::collections::HashSet;

use macroquad::miniquad::{self, KeyCode, KeyMods};
use macroquad::prelude::is_key_pressed;

/// The keys whose repeats the text fields follow.
const TRACKED: [KeyCode; 6] = [
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Home,
    KeyCode::End,
];

/// The tracked keys that went down (first press or system repeat) since the last frame began.
#[derive(Default)]
pub(super) struct KeyRepeat {
    /// The macroquad subscriber the events come from (`None` for a detached one).
    subscriber: Option<usize>,
    /// The keys down this frame.
    pressed: HashSet<KeyCode>,
    /// Events of tracked keys that arrived this frame (repeats included), before they collapse into `pressed`.
    events: u32,
}

impl miniquad::EventHandler for KeyRepeat {
    fn update(&mut self) {}

    fn draw(&mut self) {}

    fn key_down_event(&mut self, keycode: KeyCode, _modifiers: KeyMods, _repeat: bool) {
        // A repeat counts as a press: that is the whole point.
        if TRACKED.contains(&keycode) {
            self.pressed.insert(keycode);
            self.events += 1;
        }
    }
}

impl KeyRepeat {
    /// Subscribes to macroquad's input events.
    pub(super) fn subscribed() -> Self {
        Self {
            subscriber: Some(macroquad::input::utils::register_input_subscriber()),
            pressed: HashSet::new(),
            events: 0,
        }
    }

    /// A frame begins: forgets last frame's keys and takes the events that arrived since.
    pub(super) fn begin_frame(&mut self) {
        self.pressed.clear();
        self.events = 0;
        if let Some(subscriber) = self.subscriber {
            macroquad::input::utils::repeat_all_miniquad_input(self, subscriber);
        }
    }

    /// `key` went down this frame, counting the system's repeats.
    #[must_use]
    pub(super) fn pressed(&self, key: KeyCode) -> bool {
        self.pressed.contains(&key)
    }
}

impl KeyRepeat {
    /// The tracked-key events of this frame and the presses the fields can see (audit counters, `RUSTIBITES_LOG_FRAMES`).
    #[must_use]
    pub(super) fn counts(&self) -> (u32, u32) {
        (
            self.events,
            u32::try_from(self.pressed.len()).unwrap_or(u32::MAX),
        )
    }
}

/// This frame's `(events, presses)`; see [`KeyRepeat::counts`].
#[must_use]
pub(super) fn frame_counts() -> (u32, u32) {
    REPEAT.with(|cell| cell.borrow().as_ref().map_or((0, 0), KeyRepeat::counts))
}

thread_local! {
    static REPEAT: RefCell<Option<KeyRepeat>> = const { RefCell::new(None) };
}

/// Called once at the top of every window frame, before anything reads a key.
pub(super) fn begin_frame() {
    REPEAT.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(KeyRepeat::subscribed)
            .begin_frame();
    });
}

/// `key` went down this frame, with the system's repeats. Before the first [`begin_frame`] it is macroquad's plain press.
#[must_use]
pub(super) fn key_pressed(key: KeyCode) -> bool {
    REPEAT.with(|cell| match cell.borrow().as_ref() {
        Some(repeat) => repeat.pressed(key),
        None => is_key_pressed(key),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniquad::EventHandler;

    #[test]
    fn os_key_repeat_counts_as_a_press() {
        let mut repeat = KeyRepeat::default();
        // A `KeyDown { repeat: true }` is a press of Backspace this frame.
        repeat.key_down_event(KeyCode::Backspace, KeyMods::default(), true);
        assert!(repeat.pressed(KeyCode::Backspace));
        // The first press counts too, and other keys stay quiet.
        repeat.key_down_event(KeyCode::Left, KeyMods::default(), false);
        assert!(repeat.pressed(KeyCode::Left));
        assert!(!repeat.pressed(KeyCode::Delete));
        // A key that is only held (`keys_down`, no event this frame) gives no press.
        repeat.begin_frame();
        assert!(!repeat.pressed(KeyCode::Backspace) && !repeat.pressed(KeyCode::Left));
        // Keys that do not edit text are not tracked.
        repeat.key_down_event(KeyCode::A, KeyMods::default(), true);
        assert!(!repeat.pressed(KeyCode::A));
    }

    /// Audit evidence (SPEC-040, stage 1): three auto-repeats inside one slow frame reach the fields as a single press.
    #[test]
    fn repeats_inside_one_frame_collapse_into_one_press() {
        let mut repeat = KeyRepeat::default();
        for _ in 0..3 {
            repeat.key_down_event(KeyCode::Backspace, KeyMods::default(), true);
        }
        // Three events from the system, one press for the field: two deletions are lost. Stage 2 turns this into (3, 3).
        assert_eq!(repeat.counts(), (3, 1));
        repeat.begin_frame();
        assert_eq!(repeat.counts(), (0, 0));
    }
}
