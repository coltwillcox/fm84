//! F4 on a binary file: its bytes edited in place, as a hexdump. Overwrite
//! only - nothing is inserted or deleted, so every offset stays where it was.

use super::*;

/// The bytes being edited, and where the cursor is among them.
#[derive(Clone)]
pub struct HexEdit {
    pub bytes: Vec<u8>,
    /// The file as last read or saved, to mark what has changed since.
    pub saved: Vec<u8>,
    /// How many bytes differ from `saved`, kept with every write, so the
    /// title's Modified needs no comparison of the whole file.
    pub changed: usize,
    /// The byte the cursor is on - or one past the last, after typing over
    /// it, where nothing more is written.
    pub cursor: usize,
    /// In the hex column, the second digit of the byte is next.
    pub low_nibble: bool,
    /// Typing goes into the characters column, not the hex digits.
    pub in_text: bool,
    /// Each step is a byte's offset and its value before.
    pub undo: Vec<(usize, u8)>,
    pub redo: Vec<(usize, u8)>,
}

impl HexEdit {
    pub fn new(bytes: Vec<u8>) -> Self {
        HexEdit {
            saved: bytes.clone(),
            bytes,
            changed: 0,
            cursor: 0,
            low_nibble: false,
            in_text: false,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// Rows of `per_line` bytes; at least one, so an empty file has a line.
    pub fn rows(&self, per_line: usize) -> usize {
        self.bytes.len().div_ceil(per_line.max(1)).max(1)
    }

    /// Set the byte at `offset`, keeping the count of changed bytes.
    fn put(&mut self, offset: usize, value: u8) {
        let Some(byte) = self.bytes.get_mut(offset) else {
            return;
        };
        let was_changed = *byte != self.saved[offset];
        *byte = value;
        let is_changed = value != self.saved[offset];
        match (was_changed, is_changed) {
            (false, true) => self.changed += 1,
            (true, false) => self.changed -= 1,
            _ => {}
        }
    }

    /// Write `value` at the cursor as one undoable step.
    fn write(&mut self, value: u8) {
        let offset = self.cursor;
        let Some(&before) = self.bytes.get(offset) else {
            return;
        };
        self.undo.push((offset, before));
        self.redo.clear();
        self.put(offset, value);
    }

    /// A hex digit typed: the byte's first digit, then its second, which
    /// moves on to the next byte. Both are one step to undo.
    pub fn type_digit(&mut self, digit: u8) {
        let Some(&byte) = self.bytes.get(self.cursor) else {
            return;
        };
        if self.low_nibble {
            self.put(self.cursor, (byte & 0xf0) | digit);
            self.typed_over();
        } else {
            self.write((digit << 4) | (byte & 0x0f));
            self.low_nibble = true;
        }
    }

    /// A character typed in the characters column: its byte, then the next.
    pub fn type_byte(&mut self, value: u8) {
        if self.cursor < self.bytes.len() {
            self.write(value);
            self.typed_over();
        }
    }

    /// On to the byte after the one just typed - past the last, if it was.
    fn typed_over(&mut self) {
        self.cursor = (self.cursor + 1).min(self.bytes.len());
        self.low_nibble = false;
    }

    /// Move by `bytes`, kept within the file, starting a fresh byte.
    pub fn step(&mut self, bytes: isize) {
        self.go_to(self.cursor.saturating_add_signed(bytes));
    }

    /// Put the cursor on `offset`, or the last byte if it is past the end.
    pub fn go_to(&mut self, offset: usize) {
        self.cursor = offset.min(self.bytes.len().saturating_sub(1));
        self.low_nibble = false;
    }

    /// Take back the last step, or put it back: the cursor goes to it.
    pub fn undo_step(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let Some((offset, value)) = from.pop() else {
            return;
        };
        to.push((offset, self.bytes[offset]));
        self.put(offset, value);
        self.go_to(offset);
    }

    /// The file has been written: what is here is what is saved.
    pub fn mark_saved(&mut self) {
        self.saved.clone_from(&self.bytes);
        self.changed = 0;
    }
}

/// The hex digit `c` stands for.
pub fn hex_digit(c: char) -> Option<u8> {
    c.to_digit(16).map(|digit| digit as u8)
}

/// What Ctrl+G's offset reads as: hex with 0x or an h after it, else
/// decimal - as hexdump and dd write them.
pub fn parse_offset(text: &str) -> Option<usize> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix("0x").or_else(|| lower.strip_suffix('h')) {
        return usize::from_str_radix(digits, 16).ok();
    }
    text.parse().ok()
}

impl AppState {
    pub fn hex_edit(&self) -> Option<&HexEdit> {
        self.editor().and_then(|state| state.hex.as_deref())
    }

    pub fn hex_edit_mut(&mut self) -> Option<&mut HexEdit> {
        self.editor_mut().and_then(|state| state.hex.as_deref_mut())
    }

    /// Bytes on a row, as last drawn.
    pub fn hex_per_line(&self) -> usize {
        self.drawn.hex_per_line.max(1)
    }

    /// Apply `change` to the hex buffer, then bring the cursor into view and
    /// keep the title's Modified true to the bytes.
    pub fn hex_change(&mut self, change: impl FnOnce(&mut HexEdit)) {
        if let Some(state) = self.editor_mut()
            && let Some(hex) = state.hex.as_deref_mut()
        {
            change(hex);
            state.modified = hex.changed > 0;
            state.auto_scroll = true;
            state.edits += 1;
        }
    }

    /// Ctrl+G's answer: the cursor to that offset.
    pub fn hex_go_to(&mut self, text: &str) {
        match parse_offset(text) {
            Some(offset) => self.hex_change(|hex| hex.go_to(offset)),
            None if text.trim().is_empty() => {}
            None => self.find_note = Some(t!("Not an offset: {text}", text = text.trim())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_digits_make_a_byte_and_move_on() {
        let mut hex = HexEdit::new(vec![0x00, 0x11, 0x22]);
        hex.type_digit(0xa);
        assert_eq!((hex.bytes[0], hex.cursor, hex.low_nibble), (0xa0, 0, true));
        hex.type_digit(0xb);
        assert_eq!((hex.bytes[0], hex.cursor, hex.low_nibble), (0xab, 1, false));
        assert_eq!(hex.changed, 1);
        // One step to undo, both digits.
        hex.undo_step(false);
        assert_eq!((hex.bytes[0], hex.cursor, hex.changed), (0x00, 0, 0));
        hex.undo_step(true);
        assert_eq!((hex.bytes[0], hex.changed), (0xab, 1));
    }

    #[test]
    fn a_byte_typed_back_to_what_it_was_is_not_a_change() {
        let mut hex = HexEdit::new(b"abc".to_vec());
        hex.type_byte(b'x');
        assert_eq!(hex.changed, 1);
        hex.go_to(0);
        hex.type_byte(b'a');
        assert_eq!((hex.changed, hex.bytes.as_slice()), (0, b"abc".as_slice()));
    }

    #[test]
    fn nothing_is_written_past_the_end() {
        let mut hex = HexEdit::new(b"ab".to_vec());
        hex.go_to(99);
        assert_eq!(hex.cursor, 1);
        hex.type_byte(b'x');
        hex.type_byte(b'y');
        assert_eq!(hex.bytes, b"ax");
        assert_eq!(hex.cursor, 2, "past the last byte");
        hex.step(-1);
        assert_eq!(hex.cursor, 1);
        let mut empty = HexEdit::new(Vec::new());
        empty.type_digit(1);
        empty.type_byte(b'z');
        assert!(empty.bytes.is_empty() && empty.undo.is_empty());
    }

    #[test]
    fn offsets_read_as_hexdump_and_dd_write_them() {
        assert_eq!(parse_offset("0x1F"), Some(31));
        assert_eq!(parse_offset("1fh"), Some(31));
        assert_eq!(parse_offset(" 100 "), Some(100));
        assert_eq!(parse_offset("zz"), None);
    }
}
