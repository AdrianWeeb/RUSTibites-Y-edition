//! Applies a frame's text-editing events (`key_repeat::Edit`) to the menu's text targets, one by one and in arrival order (SPEC-040, D2).
//!
//! Before, a frame applied every typed character first and then at most one Backspace, one Delete and one caret key, so a slow frame lost the
//! system's repeats and reordered "a, Backspace, c". Now each event is one edit.

use macroquad::miniquad::KeyCode;

use super::key_repeat::Edit;
use crate::menu::MenuState;
use crate::value_edit::CaretKey;

/// Something text can be typed into and edited with the caret keys.
pub(super) trait TextTarget {
    /// A typed character.
    fn type_char(&mut self, character: char);
    /// Backspace.
    fn backspace(&mut self);
    /// Delete, or a caret key (`Some`), with Shift held or not.
    fn caret_key(&mut self, key: Option<CaretKey>, delete: bool, shift: bool);
}

/// The caret key a tracked key stands for (`None` for Backspace and Delete).
fn caret_of(key: KeyCode) -> Option<CaretKey> {
    match key {
        KeyCode::Left => Some(CaretKey::Left),
        KeyCode::Right => Some(CaretKey::Right),
        KeyCode::Home => Some(CaretKey::Home),
        KeyCode::End => Some(CaretKey::End),
        _ => None,
    }
}

/// Feeds `edits` to `target` in order; `true` when any event was applied.
pub(super) fn apply_edits(target: &mut impl TextTarget, edits: &[Edit], shift: bool) -> bool {
    for edit in edits {
        match *edit {
            Edit::Char(character) => target.type_char(character),
            Edit::Key(KeyCode::Backspace) => target.backspace(),
            Edit::Key(KeyCode::Delete) => target.caret_key(None, true, shift),
            Edit::Key(key) => target.caret_key(caret_of(key), false, shift),
        }
    }
    !edits.is_empty()
}

/// The editor's focused field (the Save form included).
pub(super) struct EditorTarget<'a>(pub(super) &'a mut MenuState);

impl TextTarget for EditorTarget<'_> {
    fn type_char(&mut self, character: char) {
        self.0.editor_type(character);
    }

    fn backspace(&mut self) {
        self.0.editor_backspace();
    }

    fn caret_key(&mut self, key: Option<CaretKey>, delete: bool, shift: bool) {
        self.0.editor_caret_key(key, delete, shift);
    }
}

/// The colour picker's hex box: characters and Backspace only; `changed` records whether any of them changed it.
pub(super) struct ColorPickerTarget<'a> {
    /// The menu that owns the picker.
    pub(super) state: &'a mut MenuState,
    /// Some event changed the hex text.
    pub(super) changed: bool,
}

impl TextTarget for ColorPickerTarget<'_> {
    fn type_char(&mut self, character: char) {
        self.changed |= self.state.color_picker_type(character);
    }

    fn backspace(&mut self) {
        self.changed |= self.state.color_picker_backspace();
    }

    fn caret_key(&mut self, _key: Option<CaretKey>, _delete: bool, _shift: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_field::{self, Caret, EditKeys};

    /// A one-line field over the real `text_field` caret code.
    struct Field {
        text: String,
        caret: Caret,
    }

    impl Field {
        fn new(text: &str) -> Self {
            Self {
                text: text.to_owned(),
                caret: Caret::at_end(text),
            }
        }
    }

    impl TextTarget for Field {
        fn type_char(&mut self, character: char) {
            text_field::edit(
                &mut self.text,
                &mut self.caret,
                &character.to_string(),
                usize::MAX,
                EditKeys::default(),
            );
        }

        fn backspace(&mut self) {
            let keys = EditKeys {
                backspace: true,
                ..EditKeys::default()
            };
            text_field::edit(&mut self.text, &mut self.caret, "", usize::MAX, keys);
        }

        fn caret_key(&mut self, key: Option<CaretKey>, delete: bool, shift: bool) {
            let keys = EditKeys {
                delete,
                left: key == Some(CaretKey::Left),
                right: key == Some(CaretKey::Right),
                home: key == Some(CaretKey::Home),
                end: key == Some(CaretKey::End),
                shift,
                ..EditKeys::default()
            };
            text_field::edit(&mut self.text, &mut self.caret, "", usize::MAX, keys);
        }
    }

    fn keys(code: KeyCode, times: usize) -> Vec<Edit> {
        vec![Edit::Key(code); times]
    }

    /// T1: N repeats of Backspace, Delete and the arrows inside one frame are N edits.
    #[test]
    fn repeated_keys_in_one_frame_edit_once_each() {
        let mut field = Field::new("abcdefgh");
        assert!(apply_edits(&mut field, &keys(KeyCode::Backspace, 3), false));
        assert_eq!(field.text, "abcde");
        apply_edits(&mut field, &keys(KeyCode::Left, 2), false);
        apply_edits(&mut field, &keys(KeyCode::Delete, 2), false);
        assert_eq!(field.text, "abc");
        assert_eq!(field.caret.pos, 3);
        apply_edits(&mut field, &keys(KeyCode::Home, 1), false);
        apply_edits(&mut field, &keys(KeyCode::Right, 2), false);
        assert_eq!(field.caret.pos, 2);
        assert!(!apply_edits(&mut field, &[], false));
    }

    /// T2: typed characters and Backspace interleaved in one frame give the exact text and caret.
    #[test]
    fn interleaved_characters_and_backspaces_keep_their_order() {
        let mut field = Field::new("");
        let edits = [
            Edit::Char('a'),
            Edit::Char('b'),
            Edit::Key(KeyCode::Backspace),
            Edit::Char('c'),
            Edit::Key(KeyCode::Backspace),
            Edit::Key(KeyCode::Backspace),
            Edit::Char('d'),
            Edit::Char('e'),
            Edit::Key(KeyCode::Left),
            Edit::Char('X'),
        ];
        apply_edits(&mut field, &edits, false);
        assert_eq!(field.text, "dXe");
        assert_eq!(field.caret.pos, 2);
    }

    /// T4: the text the field shows is the text the edits produced, whatever the split into frames.
    #[test]
    fn the_same_edits_split_into_frames_give_the_same_text() {
        let edits = [
            Edit::Char('7'),
            Edit::Char('1'),
            Edit::Key(KeyCode::Backspace),
            Edit::Char('2'),
            Edit::Key(KeyCode::Left),
            Edit::Key(KeyCode::Delete),
            Edit::Char('9'),
        ];
        let mut whole = Field::new("");
        apply_edits(&mut whole, &edits, false);
        let mut split = Field::new("");
        for edit in edits {
            apply_edits(&mut split, &[edit], false);
        }
        assert_eq!(whole.text, split.text);
        assert_eq!(whole.caret, split.caret);
        assert_eq!(whole.text, "79");
    }
}
