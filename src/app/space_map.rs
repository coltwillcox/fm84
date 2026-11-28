//! Alt+Shift+Enter's space map: each entry's share of the directory, drawn as
//! a bar behind its row, as in ncdu.

use super::*;

/// The bytes of each entry of a panel with the space map on.
pub struct SpaceMap {
    /// Per entry, in panel order; none for `..`, a link, or an uncounted
    /// directory.
    pub sizes: Vec<u64>,
    /// The largest, which a full bar stands for.
    pub largest: u64,
    /// The total, which shares are of.
    pub total: u64,
}

impl SpaceMap {
    /// How many of `width` cells the bar at `index` takes: at least one for
    /// anything non-empty, so a small file does not look empty.
    pub fn bar(&self, index: usize, width: u16) -> u16 {
        let size = self.sizes.get(index).copied().unwrap_or(0);
        if size == 0 || self.largest == 0 {
            return 0;
        }
        let cells = (size as u128 * width as u128 + self.largest as u128 / 2) / self.largest as u128;
        (cells as u16).clamp(1, width)
    }

    /// The entry at `index`'s share of the total, in whole percent.
    pub fn percent(&self, index: usize) -> Option<u64> {
        let size = *self.sizes.get(index)?;
        (self.total > 0).then(|| (size as u128 * 100 / self.total as u128) as u64)
    }
}

impl AppState {
    /// The space map of `side`, while it is on and the panel has not moved. A
    /// directory still being counted shows its size so far, so bars grow as
    /// counting goes.
    pub fn space_map(&self, side: Side) -> Option<SpaceMap> {
        let panel = self.panel(side);
        if panel.space_map.as_ref() != Some(&panel.dir) {
            return None;
        }
        let sizes: Vec<u64> = panel
            .children
            .iter()
            .map(|item| {
                if item.is_parent() || item.is_symlink {
                    0
                } else if item.is_dir {
                    let path = item.path_in(&panel.dir);
                    self.dir_size_so_far(&path).or_else(|| self.dir_sizes.get(&path).copied()).unwrap_or(0)
                } else {
                    item.size_bytes
                }
            })
            .collect();
        let largest = sizes.iter().copied().max().unwrap_or(0);
        let total = sizes.iter().fold(0u64, |total, size| total.saturating_add(*size));
        Some(SpaceMap { sizes, largest, total })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar's length is relative to the largest, never under a cell for
    /// anything; a share is of the total.
    #[test]
    fn bars_go_against_the_largest_and_shares_against_the_whole() {
        let map = SpaceMap {
            sizes: vec![0, 400, 100, 1],
            largest: 400,
            total: 501,
        };
        assert_eq!([0, 1, 2, 3].map(|index| map.bar(index, 40)), [0, 40, 10, 1]);
        assert_eq!(map.bar(9, 40), 0);
        assert_eq!(map.percent(1), Some(79));
        assert_eq!(map.percent(0), Some(0));
        let empty = SpaceMap { sizes: vec![0], largest: 0, total: 0 };
        assert_eq!((empty.bar(0, 40), empty.percent(0)), (0, None));
    }
}
