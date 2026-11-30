//! F11: moving through options, changing them, and the effects of a change.

use super::*;

impl AppState {
    fn options_row(&self) -> OptionRow {
        OPTION_ROWS[self.options_cursor.min(OPTION_ROWS.len() - 1)]
    }

    /// Move the highlight one row, stopping at the ends.
    pub fn options_move(&mut self, down: bool) {
        self.options_move_by(if down { 1 } else { -1 });
    }

    /// Move the highlight `rows` down (negative for up), stopping at the
    /// ends.
    pub fn options_move_by(&mut self, rows: isize) {
        self.options_cursor = self.options_cursor.saturating_add_signed(rows).min(OPTION_ROWS.len() - 1);
    }

    /// PageUp/PageDown: as many rows as F11 last showed, less one kept from
    /// the previous page. Headings take room too, so a page never passes what
    /// was on screen.
    pub fn options_page(&mut self, down: bool) {
        let page = self.drawn.options_room.saturating_sub(1).max(1) as isize;
        self.options_move_by(if down { page } else { -page });
    }

    /// Step the highlighted option, or start typing into a text one.
    pub fn options_change(&mut self, forward: bool) {
        let row = self.options_row();
        if row.is_text() {
            let mut input = TextInput::new();
            input.set(self.options.text(row).to_string());
            self.dialog = Some(Dialog::Options { editing: Some(input) });
            return;
        }
        self.options.cycle(row, forward);
        self.options_changed(row);
    }

    pub fn options_commit_edit(&mut self) {
        let Some(Dialog::Options { editing }) = &mut self.dialog else {
            return;
        };
        let Some(input) = editing.take() else {
            return;
        };
        let row = self.options_row();
        self.options.set_text(row, input.text.trim().to_string());
        self.options_changed(row);
    }

    pub fn options_cancel_edit(&mut self) {
        if let Some(Dialog::Options { editing }) = &mut self.dialog {
            *editing = None;
        }
    }

    /// Sort both panels by `key`, from Ctrl+F3..F6 or a column heading click.
    /// The current key reverses the order; another starts ascending. Saved as
    /// F11 saves it.
    pub fn sort_panels_by(&mut self, key: SortKey) {
        if self.options.sort_key == key {
            self.options.sort_descending = !self.options.sort_descending;
        } else {
            self.options.sort_key = key;
            self.options.sort_descending = false;
        }
        self.options_changed(OptionRow::SortKey);
    }

    /// Save a change, and reload the panels if it changes their contents. A
    /// failed write still keeps the change for this run.
    /// Alt+F12: the active panel between its full view and the brief one -
    /// names alone, in columns - kept for the next run.
    pub fn toggle_brief(&mut self) {
        let side = self.active_side as usize;
        self.options.brief[side] = !self.options.brief[side];
        if let Err(e) = self.options.save() {
            self.display_error(t!("Cannot save options: {e}", e));
        }
    }

    fn options_changed(&mut self, row: OptionRow) {
        crate::display::apply(&self.options);
        crate::i18n::apply(self.options.language);
        // The detail lines are cached until the cursor moves, and they use
        // the date format.
        self.cursor_detail = None;
        if row.affects_listing() {
            self.reload_panel(Side::Left, None);
            self.reload_panel(Side::Right, None);
        }
        if let Err(e) = self.options.save() {
            self.display_error(t!("Cannot save options: {e}", e));
        }
    }
}
