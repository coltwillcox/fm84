//! Ctrl+D: the directories kept to go back to.

use super::*;

impl AppState {
    /// Ctrl+D: the bookmarks, reread so hand edits show, highlighting the
    /// active
    /// panel's directory if it is one.
    pub fn open_bookmarks(&mut self) {
        let list = crate::options::load_bookmarks();
        let here = self.panel_dir(self.active_side);
        let index = list.iter().position(|path| *path == here).unwrap_or(0);
        self.dialog = Some(Dialog::Bookmarks { list, index });
    }

    /// Move the highlight by `step`, stopping at either end.
    pub fn move_bookmark_cursor(&mut self, step: isize) {
        if let Some(Dialog::Bookmarks { list, index }) = &mut self.dialog {
            *index = index.saturating_add_signed(step).min(list.len().saturating_sub(1));
        }
    }

    /// Insert or A: bookmark the active panel's directory after the
    /// highlighted
    /// one. If already kept, it is only highlighted.
    pub fn add_bookmark(&mut self) {
        let here = self.panel_dir(self.active_side);
        let Some(Dialog::Bookmarks { list, index }) = &mut self.dialog else {
            return;
        };
        match list.iter().position(|path| *path == here) {
            Some(found) => *index = found,
            None => {
                let at = if list.is_empty() { 0 } else { *index + 1 };
                list.insert(at, here);
                *index = at;
                self.save_bookmarks();
            }
        }
    }

    /// Delete or D: remove the highlighted one.
    pub fn remove_bookmark(&mut self) {
        let Some(Dialog::Bookmarks { list, index }) = &mut self.dialog else {
            return;
        };
        if *index < list.len() {
            list.remove(*index);
            *index = (*index).min(list.len().saturating_sub(1));
            self.save_bookmarks();
        }
    }

    /// Shift+Up/Shift+Down: move the highlighted one up or down.
    pub fn shift_bookmark(&mut self, up: bool) {
        let Some(Dialog::Bookmarks { list, index }) = &mut self.dialog else {
            return;
        };
        let other = if up { index.checked_sub(1) } else { Some(*index + 1).filter(|&next| next < list.len()) };
        if let Some(other) = other {
            list.swap(*index, other);
            *index = other;
            self.save_bookmarks();
        }
    }

    /// Enter: take the active panel to the highlighted one. If it is gone,
    /// say
    /// so, as Ctrl+L does, and stay.
    pub fn go_to_bookmark(&mut self) {
        let Some(Dialog::Bookmarks { list, index }) = self.dialog.take() else {
            return;
        };
        if let Some(path) = list.into_iter().nth(index) {
            let side = self.active_side;
            self.request_listing(side, path, true, None, None, Travel::GoTo);
        }
    }

    fn save_bookmarks(&mut self) {
        if let Some(Dialog::Bookmarks { list, .. }) = &self.dialog
            && let Err(e) = crate::options::save_bookmarks(list)
        {
            self.display_error(t!("Cannot save bookmarks: {e}", e));
        }
    }
}
