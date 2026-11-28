//! Shift+F2 compares the panels; = or Shift+F3 compares two files side by side.

use super::*;

// Modified times this close count as equal. FAT and exFAT keep only two
// seconds, so a file copied there and back would always look newer on one side.
// Alt+S and "overwrite all older" use the same.
use crate::sync::SAME_TIME;

/// What Shift+F2 selects on each side, by name: entries only that side has; a
/// file and a directory sharing a name, on both; and of a shared file, the
/// newer one, or both when the times match but the sizes differ. A file with no
/// modified time is judged by size alone.
pub(super) fn differences(left: &[Item], right: &[Item]) -> (HashSet<OsString>, HashSet<OsString>) {
    fn entries(items: &[Item]) -> HashMap<OsString, &Item> {
        items.iter().filter(|item| !item.is_parent()).map(|item| (item.name_os.clone(), item)).collect()
    }
    let (left, right) = (entries(left), entries(right));
    let (mut on_left, mut on_right) = (HashSet::new(), HashSet::new());
    for (name, &item) in &left {
        let Some(&other) = right.get(name) else {
            on_left.insert(name.clone());
            continue;
        };
        let (newer, older) = match (item.is_dir, other.is_dir) {
            (true, true) => continue,
            // By the gap between the times, as the sync compares them.
            (false, false) => match (item.modified_at, other.modified_at) {
                (Some(mine), Some(theirs)) if mine.duration_since(theirs).is_ok_and(|gap| gap > SAME_TIME) => (true, false),
                (Some(mine), Some(theirs)) if theirs.duration_since(mine).is_ok_and(|gap| gap > SAME_TIME) => (false, true),
                _ => {
                    let differ = item.size_bytes != other.size_bytes;
                    (differ, differ)
                }
            },
            _ => (true, true),
        };
        if newer {
            on_left.insert(name.clone());
        }
        if older {
            on_right.insert(name.clone());
        }
    }
    on_right.extend(right.into_keys().filter(|name| !left.contains_key(name)));
    (on_left, on_right)
}

impl AppState {
    /// Shift+F3 on two files: side by side if they are differing text,
    /// otherwise a status-bar note on how they compare.
    pub fn compare_files(&mut self, left: PathBuf, right: PathBuf) {
        use crate::diff::Compared;
        match crate::diff::compare(&left, &right, self.options.large_file_bytes()) {
            Ok(Compared::Text(state)) => self.screen = Screen::Diff(*state),
            Ok(Compared::Identical) => self.find_note = Some(t!("The files are identical").to_string()),
            Ok(Compared::LineEndings) => self.find_note = Some(t!("The files differ only in line endings").to_string()),
            Ok(Compared::Binary { at, sizes_differ }) => {
                let at = crate::utils::grouped(at);
                self.find_note = Some(if sizes_differ { t!("The files differ from byte {at}, and in size", at) } else { t!("The files differ from byte {at}", at) });
            }
            Err(message) => self.display_error(message),
        }
    }

    pub fn diff_mut(&mut self) -> Option<&mut crate::diff::DiffState> {
        match &mut self.screen {
            Screen::Diff(state) => Some(state),
            _ => None,
        }
    }

    pub fn close_diff(&mut self) {
        self.screen = Screen::Panels;
    }

    /// Scroll both columns by `rows`, or sideways by `columns`, within bounds.
    pub fn diff_scroll(&mut self, rows: isize, columns: isize) {
        let height = self.drawn.diff_viewport_height;
        let width = self.drawn.diff_viewport_width;
        if let Some(state) = self.diff_mut() {
            let bottom = state.rows.len().saturating_sub(height);
            state.scroll_offset = state.scroll_offset.saturating_add_signed(rows).min(bottom);
            let right_edge = state.max_line_width.saturating_sub(width);
            state.horizontal_offset = state.horizontal_offset.saturating_add_signed(columns).min(right_edge);
        }
    }

    /// Shift+F2, as in Total Commander: select in each panel what differs from
    /// the other - what only it has, and of shared files the newer, or both
    /// when only the size differs. The selection is replaced, ready for F5.
    /// Shared directories are not entered. The status bar shows how many
    /// differ.
    pub fn compare_dirs(&mut self) {
        if self.panel_busy(Side::Left) || self.panel_busy(Side::Right) {
            return;
        }
        if self.left.dir == self.right.dir {
            self.find_note = Some(t!("Both panels show the same directory").to_string());
            return;
        }
        let (left, right) = differences(&self.left.children, &self.right.children);
        self.find_note = Some(if left.is_empty() && right.is_empty() {
            t!("The directories hold the same files").to_string()
        } else {
            t!("Differ: {left} on the left, {right} on the right", left = left.len(), right = right.len())
        });
        self.left.selected = left;
        self.right.selected = right;
    }
}
