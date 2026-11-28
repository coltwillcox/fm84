//! Alt+U: the space map as its own screen - the active panel's entries as
//! blocks sized by their space, counted like Alt+Shift+Enter and growing as
//! counting goes. The panel's cursor is the chosen block, so the panel ends up
//! on what was last looked at.

use super::*;
use crate::treemap::{Direction, Tile};

impl AppState {
    /// Alt+U: the screen, with every directory in the panel counted.
    pub fn open_treemap(&mut self) {
        self.size_all_dirs();
        self.screen = Screen::Treemap;
    }

    pub fn close_treemap(&mut self) {
        self.screen = Screen::Panels;
    }

    /// Each non-empty entry, by panel index, and its bytes - a directory's as
    /// counted so far.
    pub fn treemap_sizes(&self) -> Vec<(usize, u64)> {
        let side = self.active_side;
        let Some(map) = self.space_map(side) else {
            return Vec::new();
        };
        map.sizes.iter().copied().enumerate().filter(|&(_, size)| size > 0).collect()
    }

    /// After entering another directory, its entries are counted once listed.
    pub fn keep_treemap_sized(&mut self) {
        let side = self.active_side;
        if matches!(self.screen, Screen::Treemap) && !self.panel_busy(side) && self.panel(side).space_map.as_ref() != Some(&self.panel(side).dir) {
            self.size_all_dirs();
        }
    }

    /// Which of the last drawn blocks the cursor is on.
    fn treemap_at(&self) -> Option<usize> {
        let cursor = self.panel(self.active_side).state.selected()?;
        self.drawn.treemap.iter().position(|(tile, _)| *tile == Tile::Entry(cursor))
    }

    /// An arrow: the block that way, or the largest when the cursor is on none
    /// (`..`, or an entry too small for a block).
    pub fn treemap_move(&mut self, direction: Direction) {
        let to = match self.treemap_at() {
            Some(at) => crate::treemap::neighbour(&self.drawn.treemap, at, direction),
            None => self.drawn.treemap.iter().position(|(tile, _)| matches!(tile, Tile::Entry(_))),
        };
        self.treemap_choose(to);
    }

    /// The drawn block at `index`, as the panel's cursor. The "rest" block is
    /// no single entry to put it on.
    pub fn treemap_choose(&mut self, index: Option<usize>) {
        // The blocks are as last drawn; a terminal too small for the map leaves
        // another directory's, so an index past this one's entries is not one
        // of them.
        let count = self.panel(self.active_side).children.len();
        if let Some(&(Tile::Entry(entry), _)) = index.and_then(|index| self.drawn.treemap.get(index))
            && entry < count
        {
            self.panel_mut(self.active_side).state.select(Some(entry));
        }
    }

    /// Enter: into the chosen directory, mapped in turn; on a file, back to the
    /// panel with the cursor on it.
    pub fn treemap_enter(&mut self) {
        let side = self.active_side;
        let panel = self.panel(side);
        let Some(item) = self.treemap_at().and(panel.state.selected()).and_then(|index| panel.children.get(index)) else {
            return;
        };
        if item.is_dir {
            let target = item.path_in(&panel.dir);
            self.open_dir(side, target, None);
        } else {
            self.close_treemap();
        }
    }

    /// Backspace: up a directory, the cursor on the one left.
    pub fn treemap_up(&mut self) {
        let side = self.active_side;
        let dir = self.panel(side).dir.clone();
        if let Some(parent) = dir.parent() {
            self.open_dir(side, parent.to_path_buf(), dir.file_name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blocks drawn for another directory - left by a terminal too small for
    /// the map - put no cursor past this one's entries.
    #[test]
    fn a_block_drawn_for_another_directory_is_not_chosen() {
        let dir = std::env::temp_dir().join(format!("fm84-treemap-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("only.txt"), "x").unwrap();
        let mut app_state = AppState::new();
        app_state.options = crate::options::Options::default();
        app_state.active_side = Side::Left;
        app_state.open_dir(Side::Left, dir.clone(), None);
        while app_state.panel_busy(Side::Left) {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app_state.poll_listings();
        }
        let count = app_state.left.children.len();
        let before = app_state.left.state.selected();
        app_state.drawn.treemap = vec![(Tile::Entry(count + 3), Rect::new(0, 0, 10, 5))];
        app_state.treemap_choose(Some(0));
        assert_eq!(app_state.left.state.selected(), before);
        app_state.treemap_move(Direction::Right);
        assert!(app_state.left.state.selected().is_some_and(|index| index < count));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
