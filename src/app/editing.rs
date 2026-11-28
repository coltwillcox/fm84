//! F4: the built-in editor.

use super::*;

/// What an editor save does after writing the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AfterSave {
    /// Return to editing.
    Stay,
    /// Close the editor.
    Close,
    /// Close the editor and quit fm84: the save came from F10.
    Quit,
}

/// A file's on-disk state: its modified time and size. Together they tell
/// another program's write from the version the editor read, even on a
/// filesystem with one-second timestamps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DiskStamp {
    pub modified: Option<SystemTime>,
    pub size: u64,
}

impl DiskStamp {
    /// The file at `path` now, through a link to its target - which is what a
    /// save writes. None when nothing is there.
    pub fn of(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(DiskStamp {
            modified: metadata.modified().ok(),
            size: metadata.len(),
        })
    }
}

/// The result of an editor save that did not fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Saved {
    Done,
    /// Nothing written: Ctrl+E's lines made a plan, now on screen.
    Planned,
    /// Not written: something else changed the file since the editor read it,
    /// and writing would discard that. The stamps are the file as read and as
    /// it is now.
    ChangedOnDisk {
        opened: Option<DiskStamp>,
        now: Option<DiskStamp>,
    },
}

#[derive(Clone)]
pub struct EditorState {
    pub file_path: PathBuf,
    pub lines: Vec<String>,
    pub highlighted_lines: Vec<Vec<Span<'static>>>,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub scroll_offset: usize,
    pub horizontal_offset: usize,
    pub modified: bool,
    pub auto_scroll: bool,
    /// Where a selection began; it runs from here to the cursor.
    pub selection_anchor: Option<(usize, usize)>,
    /// Undoable edits, oldest first.
    pub undo_stack: Vec<EditStep>,
    /// Undone edits, ready to redo. Cleared by any new edit.
    pub redo_stack: Vec<EditStep>,
    /// Parser state entering each line, so an edit reparses from that line, not
    /// the whole file. Empty when highlighting is off.
    pub line_states: Vec<crate::viewer::LineState>,
    /// The file's line terminator, so saving a CRLF file does not rewrite every
    /// line for a one-character change.
    pub line_ending: &'static str,
    /// The file as last read or written here, so a save can detect another
    /// program's write.
    pub disk_stamp: Option<DiskStamp>,
    /// Each line's drawn width, kept current with every edit, so the horizontal
    /// scroll bar knows the widest without measuring the file every frame.
    pub line_widths: Vec<usize>,
    /// Ctrl+E: the lines are a directory's names, not a file, and saving makes
    /// a plan of them instead of writing.
    pub dir_edit: Option<Box<DirEdit>>,
    /// The text's edit count: how the git gutter knows it changed since its
    /// marks were computed.
    pub edits: u64,
    /// A binary file's bytes, edited as a hexdump; `lines` is then unused.
    pub hex: Option<Box<HexEdit>>,
}

/// One undoable edit: the lines it replaced, and the cursor's position. How
/// many lines replaced them is computed at undo time from the buffer's change
/// in length, so nothing is recorded afterwards.
#[derive(Clone)]
pub struct EditStep {
    pub(super) first_line: usize,
    pub(super) before: Vec<String>,
    pub(super) total_lines_before: usize,
    pub(super) cursor: (usize, usize),
}

impl EditorState {
    /// An editor on a binary file's bytes.
    fn of_bytes(file_path: PathBuf, bytes: Vec<u8>, disk_stamp: Option<DiskStamp>) -> Self {
        EditorState {
            file_path,
            lines: vec![String::new()],
            highlighted_lines: Vec::new(),
            cursor_line: 0,
            cursor_col: 0,
            scroll_offset: 0,
            horizontal_offset: 0,
            modified: false,
            auto_scroll: true,
            selection_anchor: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            line_states: Vec::new(),
            line_ending: "\n",
            disk_stamp,
            line_widths: vec![0],
            dir_edit: None,
            edits: 0,
            hex: Some(Box::new(HexEdit::new(bytes))),
        }
    }

    /// Rows the text takes: its lines, or the hexdump's rows of `per_line`.
    pub fn rows(&self, per_line: usize) -> usize {
        self.hex.as_ref().map_or(self.lines.len(), |hex| hex.rows(per_line))
    }

    /// The selection as ((line, col), (line, col)) in document order, or None
    /// when empty.
    pub fn selection(&self) -> Option<((usize, usize), (usize, usize))> {
        let anchor = self.selection_anchor?;
        let cursor = (self.cursor_line, self.cursor_col);
        if anchor == cursor {
            return None;
        }
        Some(if anchor < cursor { (anchor, cursor) } else { (cursor, anchor) })
    }

    /// The selected text, '\n' between lines whatever the file uses.
    pub fn selected_text(&self) -> Option<String> {
        let ((first_line, first_col), (last_line, last_col)) = self.selection()?;

        if first_line == last_line {
            return Some(char_slice(&self.lines[first_line], first_col, last_col));
        }

        let first = &self.lines[first_line];
        let mut text = char_slice(first, first_col, first.chars().count());
        for line in &self.lines[first_line + 1..last_line] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.push_str(&char_slice(&self.lines[last_line], 0, last_col));
        Some(text)
    }

    /// The vertical scroll a frame is drawn at and keeps. It never passes the
    /// last screenful - an edit shortening the file, like deleting a Ctrl+A
    /// selection, would otherwise leave it past the end - and after a key
    /// (which sets auto_scroll) it brings the cursor into view: a paste, undo
    /// or deleted selection can each land it off screen. The mouse wheel clears
    /// auto_scroll, so reading elsewhere does not snap back to the cursor.
    pub fn scroll_in_view(&self, height: usize) -> usize {
        let height = height.max(1);
        let mut scroll = self.scroll_offset;
        if self.auto_scroll {
            if self.cursor_line < scroll {
                scroll = self.cursor_line;
            } else if self.cursor_line >= scroll + height {
                scroll = self.cursor_line + 1 - height;
            }
        }
        scroll.min(self.lines.len().saturating_sub(height))
    }

    /// The widest line, in drawn columns.
    pub fn widest_line(&self) -> usize {
        self.line_widths.iter().copied().max().unwrap_or(0)
    }

    /// Update line_widths after an edit that changed every line from `from` to
    /// `through`, plus any it added below `from` - like the highlighting,
    /// splicing added or removed lines in after `from`.
    fn measure_lines(&mut self, from: usize, through: usize) {
        let delta = self.lines.len() as isize - self.line_widths.len() as isize;
        if from < self.line_widths.len() {
            let at = from + 1;
            if delta > 0 {
                self.line_widths.splice(at..at, std::iter::repeat_n(0, delta as usize));
            } else {
                let end = (at + delta.unsigned_abs()).min(self.line_widths.len());
                self.line_widths.drain(at.min(end)..end);
            }
        }
        // Anything misaligned is measured afresh.
        if self.line_widths.len() != self.lines.len() || from >= self.lines.len() {
            self.line_widths = self.lines.iter().map(|line| crate::utils::line_display_width(line)).collect();
            return;
        }
        let last = through.max(from + delta.max(0) as usize).min(self.lines.len() - 1);
        for index in from..=last {
            self.line_widths[index] = crate::utils::line_display_width(&self.lines[index]);
        }
    }

    /// Clamp cursor_col to the current line's length.
    fn clamp_col(&mut self) {
        let line_len = self.lines[self.cursor_line].chars().count();
        self.cursor_col = self.cursor_col.min(line_len);
    }
}

/// The terminator to save with. A mixed file normalises to its dominant style;
/// a file without newlines gets "\n".
fn detect_line_ending(content: &str) -> &'static str {
    let crlf = content.matches("\r\n").count();
    let lf = content.matches('\n').count() - crlf;
    if crlf > lf { "\r\n" } else { "\n" }
}

/// A character range of a line, as a new String.
fn char_slice(line: &str, from: usize, to: usize) -> String {
    line[char_to_byte(line, from)..char_to_byte(line, to)].to_string()
}

/// Convert a char index to a byte index.
fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map(|(i, _)| i).unwrap_or(s.len())
}

#[cfg(test)]
impl AppState {
    /// Place the editor's cursor, with nothing selected.
    fn editor_state_cursor(&mut self, line: usize, col: usize) {
        if let Some(state) = self.editor_mut() {
            state.cursor_line = line;
            state.cursor_col = col;
            state.selection_anchor = None;
        }
    }
}

impl AppState {
    /// The file open in the editor, if that is what is on screen.
    pub fn editor(&self) -> Option<&EditorState> {
        match &self.screen {
            Screen::Editor(state) => Some(state),
            _ => None,
        }
    }

    pub fn editor_mut(&mut self) -> Option<&mut EditorState> {
        match &mut self.screen {
            Screen::Editor(state) => Some(state),
            _ => None,
        }
    }

    pub fn is_editing(&self) -> bool {
        matches!(self.screen, Screen::Editor(_))
    }

    pub fn open_editor(&mut self, file_path: PathBuf) -> Result<(), String> {
        use crate::viewer::{highlight_all, is_binary_file};

        let file_size = std::fs::metadata(&file_path).map_err(|e| e.to_string())?.len();
        // Taken before reading: a write in between then makes the save ask
        // needlessly, instead of silently overwriting.
        let disk_stamp = DiskStamp::of(&file_path);

        // A binary, or text with a byte that is not UTF-8 past the head the
        // binary check reads, is edited as bytes: opened as text, saving would
        // write a replacement character over each.
        let content = if is_binary_file(&file_path).unwrap_or(false) {
            None
        } else {
            String::from_utf8(std::fs::read(&file_path).map_err(|e| e.to_string())?).ok()
        };
        let Some(content) = content else {
            return self.open_bytes(file_path);
        };
        let line_ending = detect_line_ending(&content);
        let mut lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
        if content.ends_with('\n') {
            lines.push(String::new());
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        let extension = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");
        // The initial parse takes about 0.9s per megabyte, which F11's limit
        // caps; editing stays fast afterwards at any length.
        let limit = self.options.highlight_limit_bytes();
        let (highlighted_lines, line_states) = if limit > 0 && file_size <= limit {
            highlight_all(&lines, extension)
        } else {
            // Rendering falls back to plain text when these are empty.
            (Vec::new(), Vec::new())
        };
        let line_widths = lines.iter().map(|line| crate::utils::line_display_width(line)).collect();

        self.screen = Screen::Editor(EditorState {
            file_path,
            lines,
            highlighted_lines,
            cursor_line: 0,
            cursor_col: 0,
            scroll_offset: 0,
            horizontal_offset: 0,
            modified: false,
            auto_scroll: true,
            selection_anchor: None,
            line_ending,
            line_states,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            disk_stamp,
            line_widths,
            dir_edit: None,
            edits: 0,
            hex: None,
        });
        Ok(())
    }

    /// The hex editor on `file_path`'s bytes.
    fn open_bytes(&mut self, file_path: PathBuf) -> Result<(), String> {
        let disk_stamp = DiskStamp::of(&file_path);
        if disk_stamp.is_some_and(|stamp| stamp.size > crate::constants::HEX_EDIT_LIMIT) {
            return Err(t!("Cannot edit {path}: too large to edit as bytes. F3 shows it.", path = file_path.display()));
        }
        let bytes = std::fs::read(&file_path).map_err(|e| e.to_string())?;
        self.screen = Screen::Editor(EditorState::of_bytes(file_path, bytes, disk_stamp));
        Ok(())
    }

    /// R on the changed-on-disk question: reload the file, dropping the edits,
    /// keeping the cursor's line as far as the file still reaches.
    pub fn editor_reload(&mut self) -> Result<(), String> {
        let Some((path, line)) = self.editor().map(|state| (state.file_path.clone(), state.cursor_line)) else {
            return Ok(());
        };
        // Bytes stay bytes, though what is there now may read as text.
        if let Some(offset) = self.hex_edit().map(|hex| hex.cursor) {
            self.open_bytes(path)?;
            if let Some(hex) = self.hex_edit_mut() {
                hex.go_to(offset);
            }
            return Ok(());
        }
        self.open_editor(path)?;
        if let Some(state) = self.editor_mut() {
            state.cursor_line = line.min(state.lines.len().saturating_sub(1));
        }
        Ok(())
    }

    pub fn close_editor(&mut self) {
        self.screen = Screen::Panels;
        self.close_find();
    }

    /// Rehighlight from `from` down. Cheap: the cached state lets it resume
    /// mid-file and stop once the parse converges.
    pub fn editor_rehighlight_from(&mut self, from: usize) {
        self.editor_rehighlight_through(from, from);
    }

    /// Rehighlight after an edit that changed every line from `from` to
    /// `through`. The parse may stop on meeting the cache, but not before
    /// `through`: a line below an agreeing one may still be new text, and its
    /// old spans would keep showing the old content. Every edit comes through
    /// here, so line widths are maintained here too.
    pub(super) fn editor_rehighlight_through(&mut self, from: usize, through: usize) {
        if let Screen::Editor(state) = &mut self.screen {
            state.edits += 1;
            state.measure_lines(from, through);
            if state.line_states.is_empty() {
                return; // highlighting disabled for this file
            }
            let extension = state.file_path.extension().and_then(|e| e.to_str()).unwrap_or("");
            crate::viewer::highlight_through(&state.lines, extension, from, through, &mut state.highlighted_lines, &mut state.line_states);
        }
    }

    pub fn editor_scroll_up(&mut self) {
        if let Screen::Editor(state) = &mut self.screen
            && state.scroll_offset > 0
        {
            state.scroll_offset -= 1;
            state.auto_scroll = false;
        }
    }

    pub fn editor_scroll_down(&mut self) {
        let per_line = self.hex_per_line();
        if let Screen::Editor(state) = &mut self.screen {
            let max = state.rows(per_line).saturating_sub(self.drawn.editor_viewport_height);
            if state.scroll_offset < max {
                state.scroll_offset += 1;
                state.auto_scroll = false;
            }
        }
    }

    pub fn editor_scroll_left(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            state.horizontal_offset = state.horizontal_offset.saturating_sub(1);
            state.auto_scroll = false;
        }
    }

    pub fn editor_scroll_right(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            state.horizontal_offset += 1;
            state.auto_scroll = false;
        }
    }

    /// Start the view at `offset`, from a scroll bar: a line down, or a column
    /// along. Like the wheel it leaves the cursor, and the view stays until a
    /// key brings it back.
    pub fn editor_scroll_to(&mut self, vertical: bool, offset: usize) {
        let height = self.drawn.editor_viewport_height;
        let per_line = self.hex_per_line();
        if let Screen::Editor(state) = &mut self.screen {
            if vertical {
                state.scroll_offset = offset.min(state.rows(per_line).saturating_sub(height));
            } else {
                state.horizontal_offset = offset;
            }
            state.auto_scroll = false;
        }
    }

    /// Record the lines `range` covers before they are replaced. Called once
    /// per user action, with a range covering everything it touches.
    pub(super) fn push_undo(&mut self, range: std::ops::RangeInclusive<usize>) {
        if let Screen::Editor(state) = &mut self.screen {
            let last = (*range.end()).min(state.lines.len().saturating_sub(1));
            let first = (*range.start()).min(last);

            state.undo_stack.push(EditStep {
                first_line: first,
                before: state.lines[first..=last].to_vec(),
                total_lines_before: state.lines.len(),
                cursor: (state.cursor_line, state.cursor_col),
            });
        }
    }

    /// Settle the step push_undo recorded, after the action. One that changed
    /// nothing - Backspace at the very start, Delete at the very end, Ctrl+X
    /// with no selection - is dropped, so it neither costs a no-op undo nor
    /// discards the redo history. One that changed something forks the history:
    /// editing after undoing loses the old branch.
    pub(super) fn finish_edit(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            let Some(step) = state.undo_stack.last() else {
                return;
            };
            let unchanged = state.lines.len() == step.total_lines_before && state.lines[step.first_line..step.first_line + step.before.len()] == step.before[..];
            if unchanged {
                state.undo_stack.pop();
                return;
            }
            state.redo_stack.clear();
            if state.undo_stack.len() > crate::constants::UNDO_LIMIT {
                state.undo_stack.remove(0);
            }
        }
    }

    /// The range a user action will touch: the selection if any, else the
    /// fallback.
    pub(super) fn edit_range(&self, fallback: std::ops::RangeInclusive<usize>) -> std::ops::RangeInclusive<usize> {
        match self.editor().and_then(|state| state.selection()) {
            Some(((first, _), (last, _))) => first..=last,
            None => fallback,
        }
    }

    pub fn editor_undo(&mut self) {
        self.step_history(true);
    }

    pub fn editor_redo(&mut self) {
        self.step_history(false);
    }

    /// Move one step through the edit history. Undo and redo are one operation
    /// in opposite directions: apply a step, and push its inverse onto the
    /// other stack.
    fn step_history(&mut self, undoing: bool) {
        let mut changed = None;

        if let Screen::Editor(state) = &mut self.screen {
            let stack = if undoing { &mut state.undo_stack } else { &mut state.redo_stack };
            if let Some(step) = stack.pop() {
                // However many lines replaced the originals, the buffer's
                // length change tells how many to remove.
                let removed = step.total_lines_before - step.before.len();
                let replaced = state.lines.len().saturating_sub(removed);
                let end = (step.first_line + replaced).min(state.lines.len());

                let inverse = EditStep {
                    first_line: step.first_line,
                    before: state.lines[step.first_line..end].to_vec(),
                    total_lines_before: state.lines.len(),
                    cursor: (state.cursor_line, state.cursor_col),
                };

                // Every restored line is changed, not just the first.
                let through = step.first_line + step.before.len().saturating_sub(1);
                state.lines.splice(step.first_line..end, step.before);
                state.cursor_line = step.cursor.0.min(state.lines.len().saturating_sub(1));
                state.cursor_col = step.cursor.1.min(state.lines[state.cursor_line].chars().count());
                state.selection_anchor = None;
                state.modified = true;

                if state.cursor_line < state.scroll_offset {
                    state.scroll_offset = state.cursor_line;
                }

                let other = if undoing { &mut state.redo_stack } else { &mut state.undo_stack };
                other.push(inverse);
                if other.len() > crate::constants::UNDO_LIMIT {
                    other.remove(0);
                }

                changed = Some((step.first_line, through));
            }
        }

        if let Some((from, through)) = changed {
            self.editor_rehighlight_through(from, through);
        }
    }

    /// Remove the selected range, leaving the cursor at its start. Returns the
    /// line to rehighlight from, or None if nothing was selected. Shared by
    /// cut, paste, typing, Backspace and Delete.
    pub(super) fn delete_selection(&mut self) -> Option<usize> {
        let state = self.editor_mut()?;
        // An anchor at the cursor itself - Shift+Down on the last line, which
        // goes nowhere - selects nothing, but left behind it would point
        // somewhere the next edit may remove (a line joined to the one above),
        // and a later edit would cut a selection from lines that no longer
        // exist.
        let Some(((first_line, first_col), (last_line, last_col))) = state.selection() else {
            state.selection_anchor = None;
            return None;
        };

        let head = char_slice(&state.lines[first_line], 0, first_col);
        let last = &state.lines[last_line];
        let tail = char_slice(last, last_col, last.chars().count());

        state.lines.splice(first_line..=last_line, [format!("{head}{tail}")]);
        state.cursor_line = first_line;
        state.cursor_col = first_col;
        state.selection_anchor = None;
        state.modified = true;
        Some(first_line)
    }

    pub fn editor_select_all(&mut self) {
        let height = self.drawn.editor_viewport_height;
        if let Screen::Editor(state) = &mut self.screen {
            let last_line = state.lines.len().saturating_sub(1);
            state.selection_anchor = Some((0, 0));
            state.cursor_line = last_line;
            state.cursor_col = state.lines[last_line].chars().count();
            state.scroll_offset = last_line.saturating_sub(height.saturating_sub(1));
        }
    }

    pub fn editor_copy(&mut self) {
        if let Some(text) = self.editor().and_then(|state| state.selected_text()) {
            // Send it to the terminal too, reaching the system clipboard where
            // OSC 52 works.
            crate::utils::set_system_clipboard(&text);
            self.clipboard = text;
        }
    }

    pub fn editor_cut(&mut self) {
        let line = self.editor().map_or(0, |state| state.cursor_line);
        self.push_undo(self.edit_range(line..=line));
        self.editor_copy();
        if let Some(from) = self.delete_selection() {
            self.editor_rehighlight_from(from);
        }
        self.finish_edit();
    }

    pub fn editor_paste(&mut self) {
        let text = self.clipboard.clone();
        self.editor_insert_text(&text);
    }

    /// Insert text at the cursor, replacing any selection. Serves both the
    /// internal clipboard and terminal bracketed pastes.
    pub fn editor_insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let line = self.editor().map_or(0, |state| state.cursor_line);
        self.push_undo(self.edit_range(line..=line));

        // A pasted Windows clipboard arrives with CRLF; the buffer holds lines.
        let text = text.replace("\r\n", "\n");

        // A selection is replaced by the paste.
        let mut rehighlight = self.delete_selection().map(|from| (from, from));

        if let Screen::Editor(state) = &mut self.screen {
            let line = state.lines[state.cursor_line].clone();
            let head = char_slice(&line, 0, state.cursor_col);
            let tail = char_slice(&line, state.cursor_col, line.chars().count());
            let pieces: Vec<&str> = text.split('\n').collect();
            let start_line = state.cursor_line;

            if let [only] = pieces[..] {
                state.lines[start_line] = format!("{head}{only}{tail}");
                state.cursor_col += only.chars().count();
            } else {
                let last = pieces.len() - 1;
                let mut replacement = Vec::with_capacity(pieces.len());
                replacement.push(format!("{head}{}", pieces[0]));
                replacement.extend(pieces[1..last].iter().map(|piece| (*piece).to_string()));
                replacement.push(format!("{}{tail}", pieces[last]));

                state.lines.splice(start_line..=start_line, replacement);
                state.cursor_line = start_line + last;
                state.cursor_col = pieces[last].chars().count();
            }

            state.modified = true;
            state.selection_anchor = None;
            // Every line the paste wrote, down to the cursor's final line.
            let from = rehighlight.map_or(start_line, |(from, _)| from.min(start_line));
            rehighlight = Some((from, state.cursor_line));
        }

        if let Some((from, through)) = rehighlight {
            self.editor_rehighlight_through(from, through);
        }
        self.finish_edit();
    }

    /// Before a cursor move: Shift extends the selection from the old cursor,
    /// anything else drops it.
    pub fn editor_prepare_move(&mut self, extend: bool) {
        if let Screen::Editor(state) = &mut self.screen {
            if extend {
                if state.selection_anchor.is_none() {
                    state.selection_anchor = Some((state.cursor_line, state.cursor_col));
                }
            } else {
                state.selection_anchor = None;
            }
        }
    }

    pub fn editor_cursor_up(&mut self) {
        if let Screen::Editor(state) = &mut self.screen
            && state.cursor_line > 0
        {
            state.cursor_line -= 1;
            state.clamp_col();
            if state.cursor_line < state.scroll_offset {
                state.scroll_offset = state.cursor_line;
            }
        }
    }

    pub fn editor_cursor_down(&mut self) {
        if let Screen::Editor(state) = &mut self.screen
            && state.cursor_line < state.lines.len().saturating_sub(1)
        {
            state.cursor_line += 1;
            state.clamp_col();
            if state.cursor_line >= state.scroll_offset + self.drawn.editor_viewport_height {
                state.scroll_offset = state.cursor_line - self.drawn.editor_viewport_height + 1;
            }
        }
    }

    pub fn editor_cursor_left(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            if state.cursor_col > 0 {
                state.cursor_col -= 1;
            } else if state.cursor_line > 0 {
                state.cursor_line -= 1;
                state.cursor_col = state.lines[state.cursor_line].chars().count();
                if state.cursor_line < state.scroll_offset {
                    state.scroll_offset = state.cursor_line;
                }
            }
        }
    }

    pub fn editor_cursor_right(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            let line_len = state.lines[state.cursor_line].chars().count();
            if state.cursor_col < line_len {
                state.cursor_col += 1;
            } else if state.cursor_line < state.lines.len().saturating_sub(1) {
                state.cursor_line += 1;
                state.cursor_col = 0;
                if state.cursor_line >= state.scroll_offset + self.drawn.editor_viewport_height {
                    state.scroll_offset = state.cursor_line - self.drawn.editor_viewport_height + 1;
                }
            }
        }
    }

    pub fn editor_home(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            state.cursor_col = 0;
        }
    }

    pub fn editor_end(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            state.cursor_col = state.lines[state.cursor_line].chars().count();
        }
    }

    pub fn editor_page_up(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            let page = self.drawn.editor_viewport_height.saturating_sub(1);
            state.cursor_line = state.cursor_line.saturating_sub(page);
            state.scroll_offset = state.scroll_offset.saturating_sub(page);
            state.clamp_col();
        }
    }

    pub fn editor_page_down(&mut self) {
        if let Screen::Editor(state) = &mut self.screen {
            let page = self.drawn.editor_viewport_height.saturating_sub(1);
            let max_line = state.lines.len().saturating_sub(1);
            state.cursor_line = (state.cursor_line + page).min(max_line);
            let max_scroll = state.lines.len().saturating_sub(self.drawn.editor_viewport_height);
            state.scroll_offset = (state.scroll_offset + page).min(max_scroll);
            state.clamp_col();
        }
    }

    pub fn editor_insert_char(&mut self, c: char) {
        let line = self.editor().map_or(0, |state| state.cursor_line);
        self.push_undo(self.edit_range(line..=line));
        // Typing over a selection replaces it.
        self.delete_selection();
        let mut from = None;
        if let Screen::Editor(state) = &mut self.screen {
            let line = &mut state.lines[state.cursor_line];
            let byte_idx = char_to_byte(line, state.cursor_col);
            line.insert(byte_idx, c);
            state.cursor_col += 1;
            state.modified = true;
            from = Some(state.cursor_line);
        }
        if let Some(from) = from {
            self.editor_rehighlight_from(from);
        }
        self.finish_edit();
    }

    pub fn editor_backspace(&mut self) {
        let fallback = match self.editor() {
            // Joining with the line above puts that line in range too.
            Some(state) if state.cursor_col == 0 => state.cursor_line.saturating_sub(1)..=state.cursor_line,
            Some(state) => state.cursor_line..=state.cursor_line,
            None => return,
        };
        self.push_undo(self.edit_range(fallback));

        // With a selection, Backspace removes it instead of a character.
        if let Some(from) = self.delete_selection() {
            self.editor_rehighlight_from(from);
            self.finish_edit();
            return;
        }
        let mut from = None;
        if let Screen::Editor(state) = &mut self.screen {
            if state.cursor_col > 0 {
                let line = &mut state.lines[state.cursor_line];
                let byte_start = char_to_byte(line, state.cursor_col - 1);
                let byte_end = char_to_byte(line, state.cursor_col);
                line.replace_range(byte_start..byte_end, "");
                state.cursor_col -= 1;
                state.modified = true;
                from = Some(state.cursor_line);
            } else if state.cursor_line > 0 {
                let current_line = state.lines.remove(state.cursor_line);
                state.cursor_line -= 1;
                state.cursor_col = state.lines[state.cursor_line].chars().count();
                state.lines[state.cursor_line].push_str(&current_line);
                state.modified = true;
                from = Some(state.cursor_line);
                if state.cursor_line < state.scroll_offset {
                    state.scroll_offset = state.cursor_line;
                }
            }
        }
        if let Some(from) = from {
            self.editor_rehighlight_from(from);
        }
        self.finish_edit();
    }

    pub fn editor_delete(&mut self) {
        let fallback = match self.editor() {
            // At a line's end the next line is pulled up, so include it.
            Some(state) if state.cursor_col >= state.lines[state.cursor_line].chars().count() => state.cursor_line..=state.cursor_line + 1,
            Some(state) => state.cursor_line..=state.cursor_line,
            None => return,
        };
        self.push_undo(self.edit_range(fallback));

        if let Some(from) = self.delete_selection() {
            self.editor_rehighlight_from(from);
            self.finish_edit();
            return;
        }
        let mut from = None;
        if let Screen::Editor(state) = &mut self.screen {
            let line_len = state.lines[state.cursor_line].chars().count();
            if state.cursor_col < line_len {
                let line = &mut state.lines[state.cursor_line];
                let byte_start = char_to_byte(line, state.cursor_col);
                let byte_end = char_to_byte(line, state.cursor_col + 1);
                line.replace_range(byte_start..byte_end, "");
                state.modified = true;
                from = Some(state.cursor_line);
            } else if state.cursor_line < state.lines.len().saturating_sub(1) {
                let next_line = state.lines.remove(state.cursor_line + 1);
                state.lines[state.cursor_line].push_str(&next_line);
                state.modified = true;
                from = Some(state.cursor_line);
            }
        }
        if let Some(from) = from {
            self.editor_rehighlight_from(from);
        }
        self.finish_edit();
    }

    /// Save the editor's file - unless something else wrote it since it was
    /// read, when nothing is written and the caller asks first. A deleted file
    /// counts: saving would resurrect what someone meant to delete.
    pub fn editor_save(&mut self) -> Result<Saved, String> {
        if self.editor().is_some_and(|state| state.dir_edit.is_some()) {
            return self.plan_dir_edit();
        }
        if let Some(state) = self.editor() {
            let now = DiskStamp::of(&state.file_path);
            if now != state.disk_stamp {
                return Ok(Saved::ChangedOnDisk { opened: state.disk_stamp, now });
            }
        }
        self.editor_save_over()?;
        Ok(Saved::Done)
    }

    /// Save the editor's file, whatever is on disk.
    pub fn editor_save_over(&mut self) -> Result<(), String> {
        if let Screen::Editor(state) = &mut self.screen
            && state.dir_edit.is_none()
        {
            match state.hex.as_deref_mut() {
                Some(hex) => {
                    crate::fs_ops::save_file(&state.file_path, &hex.bytes).map_err(|e| e.to_string())?;
                    hex.mark_saved();
                }
                None => {
                    let content = state.lines.join(state.line_ending);
                    crate::fs_ops::save_file(&state.file_path, content.as_bytes()).map_err(|e| e.to_string())?;
                }
            }
            state.modified = false;
            // This is now what is there, so the next save must not mistake it
            // for someone else's.
            state.disk_stamp = DiskStamp::of(&state.file_path);
            // An in-place save leaves its directory's mtime alone - only
            // adding, removing or renaming entries changes it - so the watching
            // refresh never notices, and the panels would keep showing the old
            // size. Either may show the file, and a link to it may be in a
            // directory neither watches.
            self.reload_panel(Side::Left, None);
            self.reload_panel(Side::Right, None);
        }
        Ok(())
    }

    pub fn editor_is_modified(&self) -> bool {
        self.editor().is_some_and(|s| s.modified)
    }
}

mod hex;
mod lines;
pub use self::hex::*;
#[cfg(test)]
mod tests;
