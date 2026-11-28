//! Find, go to line and replace in the viewer and editor, and their prompt.

use super::*;

impl AppState {
    /// What Ctrl+F looks for: the term, as text or a regular expression. None
    /// when there is nothing to look for - or an invalid expression, reported
    /// when typed.
    pub fn find_needle(&self) -> Option<crate::find::Needle> {
        crate::find::Needle::with(&self.recall.find_term, self.recall.find_regex).ok().flatten()
    }

    /// An unusable Find or Replace term: an invalid expression. Reported, and
    /// the prompt reopened on it.
    fn refuse_term(&mut self, kind: PromptKind, term: &str) -> bool {
        let Err(message) = crate::find::Needle::with(term, self.recall.find_regex) else {
            return false;
        };
        self.display_error(message);
        let mut input = TextInput::new();
        input.set(term.to_string());
        self.dialog = Some(Dialog::Prompt(kind, input));
        true
    }

    /// The prompt and marks belong to their file. The term is kept, to offer
    /// again.
    pub(super) fn close_find(&mut self) {
        if matches!(self.dialog, Some(Dialog::Prompt(..))) {
            self.dialog = None;
        }
        self.find_shown = false;
        self.find_note = None;
    }

    /// Ask for a search term or a line number. Find opens on the last term, so
    /// Enter alone repeats it.
    pub fn open_prompt(&mut self, kind: PromptKind) {
        if (kind == PromptKind::GoToOffset) != self.hex_edit().is_some() || (kind != PromptKind::GoToOffset && !self.can_find()) {
            return;
        }
        let mut input = TextInput::new();
        if kind == PromptKind::Find {
            input.set(self.recall.find_term.clone());
        }
        self.dialog = Some(Dialog::Prompt(kind, input));
    }

    /// Only text can be searched or numbered: not a picture, nor F4's binary
    /// notice.
    pub fn can_find(&self) -> bool {
        match &self.screen {
            Screen::Editor(state) => state.hex.is_none(),
            Screen::Viewer(state) => !matches!(state.mode, ViewMode::Image | ViewMode::Audio),
            Screen::Panels | Screen::Diff(_) | Screen::Treemap => false,
        }
    }

    /// Enter on the prompt: search for the text, or go to the line.
    pub fn confirm_prompt(&mut self) {
        let Some(Dialog::Prompt(kind, input)) = self.dialog.take() else {
            return;
        };
        match kind {
            PromptKind::Find => {
                if input.text.is_empty() {
                    // Nothing to search for, so nothing to mark.
                    self.find_shown = false;
                    return;
                }
                if self.refuse_term(kind, &input.text) {
                    return;
                }
                self.recall.find_term = input.text;
                self.find(true, true);
            }
            PromptKind::GoToLine => match input.text.trim().parse::<usize>() {
                Ok(number) => self.go_to_line(number),
                Err(_) if input.text.trim().is_empty() => {}
                Err(_) => self.find_note = Some(t!("Not a line number: {text}", text = input.text.trim())),
            },
            PromptKind::GoToOffset => self.hex_go_to(&input.text),
            PromptKind::Select | PromptKind::Deselect => {
                let Some(glob) = crate::glob::Glob::new(&input.text) else {
                    return;
                };
                self.recall.select_pattern = input.text;
                self.select_by(&glob, kind == PromptKind::Select);
            }
            // What to replace, then with what. An empty search cancels; an
            // empty replacement deletes.
            PromptKind::Replace => {
                if input.text.is_empty() || self.refuse_term(kind, &input.text) {
                    return;
                }
                self.recall.find_term = input.text;
                let mut with = TextInput::new();
                with.set(self.recall.replace_with.clone());
                self.dialog = Some(Dialog::Prompt(PromptKind::ReplaceWith, with));
            }
            PromptKind::ReplaceWith => {
                self.recall.replace_with = input.text;
                self.start_replace();
            }
            PromptKind::GoTo => self.go_to_path(&input.text),
            PromptKind::Filter => {
                self.filter_before.clear();
                self.set_filter(self.active_side, &input.text);
            }
        }
    }

    /// Ctrl+R or F4 in the editor: ask what to replace, offering the selection
    /// if on one line, else Ctrl+F's last term.
    pub fn open_replace(&mut self) {
        let Some(state) = self.editor() else {
            return;
        };
        let offered = state.selected_text().filter(|text| !text.contains('\n')).unwrap_or_else(|| self.recall.find_term.clone());
        let mut input = TextInput::new();
        input.set(offered);
        self.dialog = Some(Dialog::Prompt(PromptKind::Replace, input));
    }

    /// Go to the first match from the cursor and ask about it.
    fn start_replace(&mut self) {
        let Some(needle) = self.find_needle() else {
            return;
        };
        let Some(state) = self.editor() else {
            return;
        };
        let stop_at = state.selection().map_or((state.cursor_line, state.cursor_col), |(start, _)| start);
        self.find_shown = true;
        match self.editor_find(&needle, true, true) {
            Some(wrapped) => self.dialog = Some(Dialog::Replacing { stop_at, wrapped, replaced: 0 }),
            None => self.find_note = Some(t!("Not found: {term}", term = self.recall.find_term)),
        }
    }

    /// Y or N on the current match: replace or skip it and move to the next -
    /// or, back at the start, stop. True while more remain.
    pub fn replace_step(&mut self, replace: bool) -> bool {
        let Some(Dialog::Replacing { mut stop_at, mut wrapped, mut replaced }) = self.dialog.take() else {
            return false;
        };
        let Some(needle) = self.find_needle() else {
            return false;
        };
        if replace && let Some(((line, start), (_, end))) = self.editor().and_then(EditorState::selection) {
            // A regex's groups, $1 onward, from the match.
            let text = self.editor().and_then(|state| state.lines.get(line).cloned()).unwrap_or_default();
            let with = needle.expand(&text, start, &self.recall.replace_with);
            self.replace_selection(&with);
            replaced += 1;
            // Wrapped back to the starting line, text inserted before the
            // starting point moves the starting point too.
            if wrapped && line == stop_at.0 && start < stop_at.1 {
                stop_at.1 = (stop_at.1 + with.chars().count()).saturating_sub(end - start);
            }
        }
        // Onward from the cursor, past the match: never into the inserted text,
        // so replacing "a" with "aa" cannot loop forever.
        let next = self.editor_find(&needle, true, false);
        let at = self.editor().and_then(EditorState::selection).map(|(start, _)| start);
        // Done after one wrap back to the start - or a second wrap, which is
        // how it gets there when the last match before the start was replaced
        // and none remain after: continuing would find its own insertions
        // forever.
        let finished = |went_round: bool, at: (usize, usize)| (wrapped && went_round) || ((wrapped || went_round) && at >= stop_at);
        match (next, at) {
            (Some(went_round), Some(at)) if !finished(went_round, at) => {
                wrapped |= went_round;
                self.dialog = Some(Dialog::Replacing { stop_at, wrapped, replaced });
                true
            }
            _ => {
                self.finish_replace(replaced);
                false
            }
        }
    }

    /// A on the current match: replace it and all the rest, wrapping to the
    /// start, as one Ctrl+Z step.
    pub fn replace_all(&mut self) {
        let Some(state) = self.editor_mut() else {
            return;
        };
        let before = state.lines.clone();
        let cursor = (state.cursor_line, state.cursor_col);
        // Each replacement records its own step; those are dropped, and one for
        // the whole lot recorded instead.
        let history = std::mem::take(&mut state.undo_stack);
        // Highlighting is paused while replacing - redone after each, a line
        // with three matches was parsed three times, and 60,000 replacements
        // took over a second - and done once at the end over the changed lines.
        let line_states = std::mem::take(&mut state.line_states);
        while self.replace_step(true) {}
        if let Some(state) = self.editor_mut() {
            state.line_states = line_states;
            let changed = state.lines != before;
            if changed && !state.line_states.is_empty() {
                // A replacement contains no line break, so lines stay put; if
                // not, it is the whole file.
                let differs = |index: &usize| state.lines.get(*index) != before.get(*index);
                let (first, last) = if state.lines.len() == before.len() {
                    let last_index = state.lines.len().saturating_sub(1);
                    ((0..state.lines.len()).find(differs).unwrap_or(0), (0..state.lines.len()).rev().find(differs).unwrap_or(last_index))
                } else {
                    (0, state.lines.len().saturating_sub(1))
                };
                let extension = state.file_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
                crate::viewer::highlight_through(&state.lines, &extension, first, last, &mut state.highlighted_lines, &mut state.line_states);
            }
            state.undo_stack = history;
            if changed {
                state.undo_stack.push(EditStep {
                    first_line: 0,
                    total_lines_before: before.len(),
                    before,
                    cursor,
                });
                if state.undo_stack.len() > crate::constants::UNDO_LIMIT {
                    state.undo_stack.remove(0);
                }
            }
        }
    }

    /// Esc on the current match, or none left: say how many were replaced.
    pub fn finish_replace(&mut self, replaced: usize) {
        if let Some(Dialog::Replacing { .. }) = self.dialog {
            self.dialog = None;
        }
        self.find_note = Some(match replaced {
            0 => t!("Nothing replaced").to_string(),
            count => tn!(count, "Replaced {count}", "Replaced {count}", count),
        });
    }

    /// Replace the selection with `text`, as one undo step. Typing and pasting
    /// already do this; empty text, which deletes the selection, is the case
    /// they miss.
    fn replace_selection(&mut self, text: &str) {
        if !text.is_empty() {
            self.editor_insert_text(text);
            return;
        }
        let line = self.editor().map_or(0, |state| state.cursor_line);
        self.push_undo(self.edit_range(line..=line));
        if let Some(from) = self.delete_selection() {
            self.editor_rehighlight_from(from);
        }
        self.finish_edit();
    }

    /// Move to and select the next or previous match of find_term. `fresh` is a
    /// new search from the prompt, which may find the match under the cursor;
    /// F3 and Shift+F3 move past it.
    pub fn find(&mut self, forward: bool, fresh: bool) {
        let Some(needle) = self.find_needle() else {
            // F3 with no search yet asks what to look for.
            self.open_prompt(PromptKind::Find);
            return;
        };
        if !self.can_find() {
            return;
        }
        self.find_shown = true;

        let found = if self.is_editing() { self.editor_find(&needle, forward, fresh) } else { self.viewer_find(&needle, forward, fresh) };
        self.find_note = match found {
            None => Some(t!("Not found: {term}", term = self.recall.find_term)),
            Some(true) => Some(if forward { t!("Wrapped to the top") } else { t!("Wrapped to the bottom") }.to_string()),
            Some(false) => None,
        };
    }

    /// Some(wrapped) when a match was found and selected.
    fn editor_find(&mut self, needle: &crate::find::Needle, forward: bool, fresh: bool) -> Option<bool> {
        let height = self.drawn.editor_viewport_height.max(1);
        let state = self.editor_mut()?;
        let cursor = (state.cursor_line, state.cursor_col);
        let start = state.selection().map_or(cursor, |(start, _)| start);
        // A match is selected from its start to the cursor at its end, so
        // forward from the cursor is past it and backward from its start is
        // before it.
        let from = if forward && !fresh { cursor } else { start };

        let lines = &state.lines;
        let found = crate::find::search(needle, lines.len(), |index| lines[index].clone(), from, forward)?;
        state.selection_anchor = Some((found.line, found.start));
        state.cursor_line = found.line;
        state.cursor_col = found.end;
        state.auto_scroll = true;
        if found.line < state.scroll_offset || found.line >= state.scroll_offset + height {
            state.scroll_offset = found.line.saturating_sub(height / 3);
        }
        Some(found.wrapped)
    }

    fn viewer_find(&mut self, needle: &crate::find::Needle, forward: bool, fresh: bool) -> Option<bool> {
        let (height, width) = (self.drawn.viewer_rows(), self.drawn.viewer_viewport_width.max(1));
        let state = self.viewer_mut()?;
        // From the visible match if there is one, else from the top of the
        // view.
        let from = match state.selected_range() {
            Some((_, end)) if forward && !fresh => end,
            Some((start, _)) => start,
            None => {
                let (line, from, _) = state.row(state.scroll_offset);
                (line, from)
            }
        };

        let found = crate::find::search(needle, state.line_count(), |index| state.line_text(index), from, forward)?;
        state.selection = Some(((found.line, found.start), (found.line, found.end)));
        // Scrolled by rows, which are lines unless wrapping.
        let row = state.row_of(found.line, found.start);
        if row < state.scroll_offset || row >= state.scroll_offset + height {
            let max = state.total_lines.saturating_sub(height);
            state.scroll_offset = row.saturating_sub(height / 3).min(max);
        }
        // Sideways in columns, as it scrolls: a match after wide characters is
        // further along than its character index.
        if !state.wrapping() {
            let text = state.line_text(found.line);
            let (start, end) = (crate::utils::display_column(&text, found.start), crate::utils::display_column(&text, found.end));
            if start < state.horizontal_offset || end > state.horizontal_offset + width {
                state.horizontal_offset = start.saturating_sub(width / 4);
            }
        }
        Some(found.wrapped)
    }

    /// Ctrl+G: put the cursor at the start of a line, counted from 1. A number
    /// past the end goes to the last line. In the viewer the line goes to the
    /// top, as far as the file's end allows.
    pub fn go_to_line(&mut self, number: usize) {
        if self.is_editing() {
            let height = self.drawn.editor_viewport_height.max(1);
            if let Screen::Editor(state) = &mut self.screen {
                let line = number.clamp(1, state.lines.len().max(1)) - 1;
                state.selection_anchor = None;
                state.cursor_line = line;
                state.cursor_col = 0;
                state.auto_scroll = true;
                if line < state.scroll_offset || line >= state.scroll_offset + height {
                    state.scroll_offset = line.saturating_sub(height / 3);
                }
            }
        } else if let Screen::Viewer(state) = &mut self.screen {
            let line = number.clamp(1, state.line_count().max(1)) - 1;
            state.scroll_offset = state.row_of(line, 0).min(state.total_lines.saturating_sub(self.drawn.viewer_rows()));
        }
    }
}
