//! Key presses with the operating system's auto-repeat, for the keys that edit text.
//!
//! macroquad 0.4 only marks a key in `is_key_pressed` when the event is not a repeat, so holding Backspace deleted a single character. `TMP_InputField`
//! repeats while the key is held, at the rate the system sets. This module subscribes to the miniquad events (`utils::register_input_subscriber`) and
//! answers "did this key go down this frame, counting the system's repeats?" for Backspace, Delete, the arrows, Home and End.

use std::cell::RefCell;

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

/// One text-editing event, in the order the system delivered it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edit {
    /// A typed character (control characters included; the fields filter them).
    Char(char),
    /// A tracked key went down (first press or system repeat).
    Key(KeyCode),
}

/// The tracked keys that went down (first press or system repeat) since the last frame began, one count per event (SPEC-040, D2).
#[derive(Default)]
pub(super) struct KeyRepeat {
    /// The macroquad subscriber the events come from (`None` for a detached one).
    subscriber: Option<usize>,
    /// How many times each tracked key went down this frame (`TRACKED` order).
    counts: [u32; TRACKED.len()],
    /// Characters and tracked keys of this frame in arrival order, so "a, Backspace, c" in one frame stays "c" after "a" is erased.
    log: Vec<Edit>,
}

impl miniquad::EventHandler for KeyRepeat {
    fn update(&mut self) {}

    fn draw(&mut self) {}

    fn key_down_event(&mut self, keycode: KeyCode, _modifiers: KeyMods, _repeat: bool) {
        // A repeat counts as a press: that is the whole point.
        if let Some(index) = TRACKED.iter().position(|key| *key == keycode) {
            self.counts[index] += 1;
            self.log.push(Edit::Key(keycode));
        }
    }

    fn char_event(&mut self, character: char, _modifiers: KeyMods, _repeat: bool) {
        self.log.push(Edit::Char(character));
    }
}

impl KeyRepeat {
    /// Subscribes to macroquad's input events.
    pub(super) fn subscribed() -> Self {
        Self {
            subscriber: Some(macroquad::input::utils::register_input_subscriber()),
            ..Self::default()
        }
    }

    /// A frame begins: forgets last frame's keys and takes the events that arrived since.
    pub(super) fn begin_frame(&mut self) {
        self.counts = [0; TRACKED.len()];
        self.log.clear();
        if let Some(subscriber) = self.subscriber {
            macroquad::input::utils::repeat_all_miniquad_input(self, subscriber);
        }
    }

    /// How many times `key` went down this frame, counting the system's repeats.
    #[must_use]
    pub(super) fn count(&self, key: KeyCode) -> u32 {
        TRACKED
            .iter()
            .position(|tracked| *tracked == key)
            .map_or(0, |index| self.counts[index])
    }

    /// `key` went down this frame, counting the system's repeats.
    #[must_use]
    pub(super) fn pressed(&self, key: KeyCode) -> bool {
        self.count(key) > 0
    }

    /// This frame's characters and tracked keys, in arrival order.
    #[must_use]
    pub(super) fn edits(&self) -> &[Edit] {
        &self.log
    }

    /// The tracked-key events of this frame and the presses the fields can see (audit counters, `RUSTIBITES_LOG_FRAMES`).
    #[must_use]
    pub(super) fn counts(&self) -> (u32, u32) {
        let presses = self.counts.iter().sum();
        (presses, presses)
    }
}

/// This frame's `(events, presses)`; see [`KeyRepeat::counts`].
#[must_use]
pub(super) fn frame_counts() -> (u32, u32) {
    REPEAT.with(|cell| cell.borrow().as_ref().map_or((0, 0), KeyRepeat::counts))
}

/// This frame's characters and tracked keys in arrival order (a copy: several menus read it in one frame).
#[must_use]
pub(super) fn frame_edits() -> Vec<Edit> {
    REPEAT.with(|cell| {
        cell.borrow()
            .as_ref()
            .map_or_else(Vec::new, |repeat| repeat.edits().to_vec())
    })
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

    /// T1 (SPEC-040, D2): every auto-repeat inside one slow frame reaches the fields, none collapses.
    #[test]
    fn repeats_inside_one_frame_are_all_counted() {
        let mut repeat = KeyRepeat::default();
        for _ in 0..3 {
            repeat.key_down_event(KeyCode::Backspace, KeyMods::default(), true);
        }
        repeat.key_down_event(KeyCode::Delete, KeyMods::default(), true);
        repeat.key_down_event(KeyCode::Left, KeyMods::default(), true);
        repeat.key_down_event(KeyCode::Left, KeyMods::default(), true);
        assert_eq!(repeat.count(KeyCode::Backspace), 3);
        assert_eq!(repeat.count(KeyCode::Delete), 1);
        assert_eq!(repeat.count(KeyCode::Left), 2);
        assert_eq!(repeat.counts(), (6, 6));
        repeat.begin_frame();
        assert_eq!(repeat.counts(), (0, 0));
        assert_eq!(repeat.count(KeyCode::Backspace), 0);
    }

    /// Characters and tracked keys keep the order the system delivered them in.
    #[test]
    fn characters_and_keys_keep_their_arrival_order() {
        let mut repeat = KeyRepeat::default();
        repeat.char_event('a', KeyMods::default(), false);
        repeat.key_down_event(KeyCode::Backspace, KeyMods::default(), false);
        repeat.char_event('c', KeyMods::default(), false);
        repeat.key_down_event(KeyCode::A, KeyMods::default(), false);
        assert_eq!(
            repeat.edits(),
            [
                Edit::Char('a'),
                Edit::Key(KeyCode::Backspace),
                Edit::Char('c')
            ]
        );
        repeat.begin_frame();
        assert!(repeat.edits().is_empty());
    }
}
