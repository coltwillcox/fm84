//! A line of text being typed, and its cursor: the rename field, prompts, and
//! dialog fields.

use super::*;

/// Reusable single-line text input with cursor.
#[derive(Clone)]
pub struct TextInput {
    pub text: String,
    pub cursor: usize,
    /// Where a selection began, Shift held; it runs to the cursor. None, or
    /// at the cursor, for none.
    pub anchor: Option<usize>,
}

impl TextInput {
    pub fn new() -> Self {
        Self { text: String::new(), cursor: 0, anchor: None }
    }

    /// The same, each character drawn as a dot: a password field.
    pub fn masked(&self) -> TextInput {
        TextInput {
            text: "\u{2022}".repeat(self.text.chars().count()),
            cursor: self.cursor,
            anchor: self.anchor,
        }
    }

    pub fn set(&mut self, value: String) {
        self.cursor = value.chars().count();
        self.text = value;
        self.anchor = None;
    }

    fn byte_index(&self) -> usize {
        self.byte_at(self.cursor)
    }

    /// The byte where character `at` starts, or the end.
    fn byte_at(&self, at: usize) -> usize {
        self.text.char_indices().nth(at).map(|(i, _)| i).unwrap_or(self.text.len())
    }

    /// The selection, as a character range, when there is one.
    pub fn selection(&self) -> Option<std::ops::Range<usize>> {
        let len = self.text.chars().count();
        let (anchor, cursor) = (self.anchor?.min(len), self.cursor.min(len));
        (anchor != cursor).then(|| anchor.min(cursor)..anchor.max(cursor))
    }

    /// The selected text, if any.
    pub fn selected_text(&self) -> Option<String> {
        let range = self.selection()?;
        Some(self.text[self.byte_at(range.start)..self.byte_at(range.end)].to_string())
    }

    /// Remove the selected text, the cursor where it was. False if there was
    /// none.
    pub fn delete_selection(&mut self) -> bool {
        let selected = self.selection();
        self.anchor = None;
        let Some(range) = selected else {
            return false;
        };
        let (start, end) = (self.byte_at(range.start), self.byte_at(range.end));
        self.text.replace_range(start..end, "");
        self.cursor = range.start;
        true
    }

    /// Select everything, the cursor at the end.
    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.text.chars().count();
    }

    /// Before a move: with Shift, a selection starts where the cursor is, or
    /// goes on; without, any selection ends.
    fn extend(&mut self, selecting: bool) {
        if !selecting {
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
    }

    /// Left, Shift selecting. Without Shift, Left on a selection goes to
    /// its start, as in a browser's fields.
    pub fn move_left_selecting(&mut self, selecting: bool) {
        if let (false, Some(range)) = (selecting, self.selection()) {
            self.anchor = None;
            self.cursor = range.start;
            return;
        }
        self.extend(selecting);
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// Right, Shift selecting; without, to a selection's end.
    pub fn move_right_selecting(&mut self, selecting: bool) {
        if let (false, Some(range)) = (selecting, self.selection()) {
            self.anchor = None;
            self.cursor = range.end;
            return;
        }
        self.extend(selecting);
        let len = self.text.chars().count();
        if self.cursor < len {
            self.cursor += 1;
        }
    }

    pub fn move_home_selecting(&mut self, selecting: bool) {
        self.extend(selecting);
        self.cursor = 0;
    }

    pub fn move_end_selecting(&mut self, selecting: bool) {
        self.extend(selecting);
        self.cursor = self.text.chars().count();
    }

    /// Put the cursor on the character `column` cells in, or after the last if
    /// past it - for a click on a field drawn from its start, as a fitting one
    /// is.
    pub fn cursor_to_column(&mut self, column: usize) {
        self.anchor = None;
        let mut used = 0;
        self.cursor = self
            .text
            .chars()
            .take_while(|&character| {
                used += crate::utils::display_width(&character.to_string()).max(1);
                used <= column
            })
            .count();
    }

    /// A character typed, in place of any selection.
    pub fn insert(&mut self, c: char) {
        self.delete_selection();
        let idx = self.byte_index();
        self.text.insert(idx, c);
        self.cursor += 1;
    }

    /// Text pasted, in place of any selection: one line, so line ends and
    /// other control characters are left out.
    pub fn insert_text(&mut self, text: &str) {
        self.delete_selection();
        // In one piece: a character at a time, each found from the start, took
        // seconds for a long paste.
        let line: String = text.chars().filter(|character| !character.is_control()).collect();
        let idx = self.byte_index();
        self.text.insert_str(idx, &line);
        self.cursor += line.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        if self.cursor > 0 {
            let byte_start = self.text.char_indices().nth(self.cursor - 1).map(|(i, _)| i).unwrap_or(0);
            let byte_end = self.byte_index();
            self.text.replace_range(byte_start..byte_end, "");
            self.cursor -= 1;
        }
    }

    pub fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }
        let len = self.text.chars().count();
        if self.cursor < len {
            let byte_start = self.byte_index();
            let byte_end = self.text.char_indices().nth(self.cursor + 1).map(|(i, _)| i).unwrap_or(self.text.len());
            self.text.replace_range(byte_start..byte_end, "");
        }
    }

    /// A field's spans with the cursor in it: before, on and after it. Past the
    /// end, the terminal cursor sits after the last character, which is marked
    /// for it - a cell of its own would show as a space the text lacks. Classic
    /// draws its cursor as a cell and needs one; so does an empty field, for
    /// the cursor to be visible at all.
    fn spans_around(&self, first: usize, before: &str, under: Option<char>, after: &str, text_style: Style, cursor_style: Style) -> Vec<Span<'static>> {
        let selection = self.selection();
        // `text`, starting at character `from`, in runs: selected ones
        // reversed.
        let runs = |text: &str, from: usize, style: Style| -> Vec<Span<'static>> {
            let mut spans: Vec<Span<'static>> = Vec::new();
            let mut run = String::new();
            let mut run_selected = false;
            for (offset, character) in text.chars().enumerate() {
                let selected = selection.as_ref().is_some_and(|range| range.contains(&(from + offset)));
                if selected != run_selected && !run.is_empty() {
                    spans.push(Span::styled(crate::utils::printable_name(&run), if run_selected { style.add_modifier(Modifier::REVERSED) } else { style }));
                    run.clear();
                }
                run_selected = selected;
                run.push(character);
            }
            if !run.is_empty() {
                spans.push(Span::styled(crate::utils::printable_name(&run), if run_selected { style.add_modifier(Modifier::REVERSED) } else { style }));
            }
            spans
        };
        let cursor = first + before.chars().count();
        let mut spans = runs(before, first, text_style);
        match under {
            Some(character) => {
                spans.push(Span::styled(crate::utils::printable_name(&character.to_string()), cursor_style));
                spans.extend(runs(after, cursor + 1, text_style));
            }
            None if crate::display::classic_cursor() => spans.push(Span::styled(" ", cursor_style)),
            None => match before.char_indices().last() {
                Some((last, _)) => {
                    spans = runs(&before[..last], first, text_style);
                    spans.extend(runs(&before[last..], cursor - 1, text_style.add_modifier(CURSOR_AFTER)));
                }
                None => spans.push(Span::styled(" ", cursor_style.add_modifier(PAST_END))),
            },
        }
        spans
    }

    /// Styled spans with a block cursor, windowed to `width` columns so the
    /// cursor stays in view. Otherwise a name longer than its field would be
    /// clipped at the edge, cursor and all: you would type where you cannot
    /// see.
    pub fn cursor_spans_within(&self, width: usize, text_style: Style, cursor_style: Style) -> Vec<Span<'static>> {
        if width == 0 {
            return Vec::new();
        }

        let cell = |character: char| crate::utils::display_width(&character.to_string()).max(1);
        let characters: Vec<char> = self.text.chars().collect();
        let cursor = self.cursor.min(characters.len());
        let under = characters.get(cursor).copied();
        let at_cursor = under.unwrap_or(' ');

        // A cursor past the end still needs its own cell.
        let whole: usize = characters.iter().map(|&c| cell(c)).sum::<usize>() + 1;

        // Everything fits: start at the beginning. Otherwise scroll so the
        // cursor is at the right edge, where typing keeps it.
        let mut first = 0;
        if whole > width {
            let mut used = cell(at_cursor);
            first = cursor;
            while first > 0 && used + cell(characters[first - 1]) <= width {
                first -= 1;
                used += cell(characters[first]);
            }
        }

        let before: String = characters[first..cursor].iter().collect();
        let mut used = crate::utils::display_width(&before) + cell(at_cursor);
        let mut after = String::new();
        for &character in characters.iter().skip(cursor + 1) {
            let this = cell(character);
            if used + this > width {
                break;
            }
            used += this;
            after.push(character);
        }

        // A rename field opens on the existing name, which can hold anything;
        // the width is unchanged, a control character taking one column like
        // the '.' that replaces it.
        self.spans_around(first, &before, under, &after, text_style, cursor_style)
    }

    /// Styled spans with a block cursor, for a field wide enough for its text.
    pub fn cursor_spans(&self, text_style: Style, cursor_style: Style) -> Vec<Span<'static>> {
        let byte_idx = self.byte_index();
        let before = self.text[..byte_idx].to_string();
        let rest = &self.text[byte_idx..];
        let mut chars = rest.chars();
        let under = chars.next();
        let after: String = chars.collect();

        self.spans_around(0, &before, under, &after, text_style, cursor_style)
    }
}

/// Marks the cursor's cell past the end of the text - in an empty field, the
/// only place it can be - for the UI to colour like what follows the field. An
/// otherwise unused modifier, which the UI removes.
pub const PAST_END: Modifier = Modifier::HIDDEN;

/// Marks the last typed character, with the cursor past the end: the terminal
/// cursor goes right after it. Another unused modifier, removed by the UI.
pub const CURSOR_AFTER: Modifier = Modifier::CROSSED_OUT;

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> TextInput {
        let mut input = TextInput::new();
        input.set(text.to_string());
        input
    }

    #[test]
    fn a_selection_runs_from_where_shift_began_to_the_cursor() {
        let mut input = typed("héllo");
        input.move_left_selecting(true);
        input.move_left_selecting(true);
        assert_eq!((input.selection(), input.selected_text().as_deref()), (Some(3..5), Some("lo")));
        // Back across where it began, it runs the other way.
        input.move_end_selecting(true);
        assert_eq!(input.selection(), None);
        input.move_home_selecting(true);
        assert_eq!(input.selected_text().as_deref(), Some("héllo"));
        input.move_right_selecting(false);
        assert_eq!((input.cursor, input.selection()), (5, None));
    }

    /// A long paste goes in at once, not a character at a time - which took
    /// seconds for 64 KiB.
    #[test]
    fn a_long_paste_goes_in_quickly() {
        let mut input = typed("[]");
        input.move_left_selecting(false);
        let text = "é".repeat(256 * 1024);
        let started = std::time::Instant::now();
        input.insert_text(&text);
        assert!(started.elapsed() < std::time::Duration::from_secs(1), "{:?}", started.elapsed());
        assert_eq!((input.text.len(), input.cursor), (text.len() + 2, 256 * 1024 + 1));
        assert!(input.text.starts_with("[é") && input.text.ends_with("é]"));
    }

    #[test]
    fn typing_deleting_and_pasting_replace_the_selection() {
        let mut input = typed("one two");
        input.move_home_selecting(false);
        for _ in 0..3 {
            input.move_right_selecting(true);
        }
        input.insert('1');
        assert_eq!((input.text.as_str(), input.cursor), ("1 two", 1));
        input.select_all();
        input.backspace();
        assert_eq!((input.text.as_str(), input.cursor), ("", 0));
        input.set("ab".to_string());
        input.move_left_selecting(true);
        input.delete_forward();
        assert_eq!(input.text, "a");
        input.select_all();
        input.insert_text("x\ny\tz");
        assert_eq!((input.text.as_str(), input.cursor), ("xyz", 3));
    }

    /// Selected characters are drawn reversed; the rest as they were.
    #[test]
    fn a_selection_is_drawn_reversed() {
        let mut input = typed("abcd");
        input.move_left_selecting(false);
        input.move_left_selecting(true);
        input.move_left_selecting(true);
        let spans = input.cursor_spans(Style::new(), Style::new().add_modifier(Modifier::BOLD));
        let reversed: String = spans.iter().filter(|span| span.style.add_modifier.contains(Modifier::REVERSED)).map(|span| span.content.as_ref()).collect();
        let all: String = spans.iter().map(|span| span.content.as_ref()).collect();
        // The cursor is on b, the start of the selection; c is selected after it.
        assert_eq!((all.as_str(), reversed.as_str()), ("abcd", "c"));
    }
}
