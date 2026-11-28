//! Tabs, the drive and tab strips above the panels, and the drive picker.

use super::*;

/// A panel tab: a place to return to - the directory, the cursor's entry and
/// the selection there - and its history, for Alt+Left and Alt+Right. The
/// history lives here even for the shown tab, since nothing else in the panel
/// keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub dir: PathBuf,
    pub cursor: Option<OsString>,
    pub selected: HashSet<OsString>,
    pub back: Vec<Visit>,
    pub forward: Vec<Visit>,
}

impl Tab {
    pub fn new(dir: PathBuf) -> Self {
        Tab {
            dir,
            cursor: None,
            selected: HashSet::new(),
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

/// One panel's tabs. The panel's own fields - directory, cursor, selection -
/// are the shown tab, so everything else works without knowing about tabs. That
/// tab's entry here is updated only when the panel leaves it; the rest wait as
/// they were left.
pub struct Tabs {
    pub list: Vec<Tab>,
    pub active: usize,
    pub strip: Strip,
}

impl Tabs {
    pub fn new(dirs: Vec<PathBuf>, active: usize) -> Self {
        let mut list: Vec<Tab> = dirs.into_iter().map(Tab::new).collect();
        if list.is_empty() {
            list.push(Tab::new(PathBuf::from(".")));
        }
        let active = active.min(list.len() - 1);
        Tabs { list, active, strip: Strip::default() }
    }
}

/// A tab being switched to: its selection, and how to restore the tabs if its
/// directory proves unreadable.
pub(super) struct TabSwitch {
    pub(super) selected: HashSet<OsString>,
    pub(super) undo: TabUndo,
}

pub(super) enum TabUndo {
    /// The previously active tab.
    Active(usize),
    /// The closed tab, and its position.
    Reopen(usize, Tab),
}

/// What a click at `column` hits along a strip.
fn strip_hit(strip: &Strip, column: u16) -> Option<StripHit> {
    let index = slot_at(&strip.slots, column.checked_sub(strip.area.x)?)?;
    strip.hits.get(index).copied()
}

/// Which slot of a strip a column falls in, from the strip's left edge. None
/// for the gaps: the strip's leading space, and everything past the last icon,
/// where the mount's name is written.
pub(super) fn slot_at(slots: &[(u16, u16)], offset: u16) -> Option<usize> {
    slots.iter().position(|&(start, width)| offset >= start && offset < start + width)
}

impl AppState {
    /// Restore a tab switch that failed.
    pub(super) fn undo_tab(&mut self, side: Side, tab: Option<TabSwitch>) {
        let Some(tab) = tab else {
            return;
        };
        let tabs = &mut self.panel_mut(side).tabs;
        match tab.undo {
            TabUndo::Active(previous) => tabs.active = previous,
            TabUndo::Reopen(index, closed) => {
                tabs.list.insert(index, closed);
                tabs.active = index;
            }
        }
    }

    /// Which panel's drive strip a position is on, if either.
    pub fn drive_strip_at(&self, column: u16, row: u16) -> Option<Side> {
        let position = Position::new(column, row);
        Side::BOTH.into_iter().find(|&side| self.drive_strips[side].area.contains(position))
    }

    /// The panel and what a click hit, when it was a drive icon or an arrow.
    /// The strip spans its half, so most of it is neither: the label beside
    /// them, or past the last one, is nothing.
    pub fn drive_at(&self, column: u16, row: u16) -> Option<(Side, StripHit)> {
        let side = self.drive_strip_at(column, row)?;
        let strip = &self.drive_strips[side];
        let hit = strip_hit(strip, column)?;
        match hit {
            StripHit::Item(mount) if mount >= self.mounts.len() => None,
            _ => Some((side, hit)),
        }
    }

    /// Scroll a panel's drive strip a page, when it does not all fit.
    pub fn scroll_drive_strip(&mut self, side: Side, forward: bool) {
        let strip = &mut self.drive_strips[side];
        strip.scroll(forward);
    }

    /// Which panel's tab strip a position is on, if either.
    pub fn tab_strip_at(&self, column: u16, row: u16) -> Option<Side> {
        let position = Position::new(column, row);
        if self.left.tabs.strip.area.contains(position) {
            Some(Side::Left)
        } else if self.right.tabs.strip.area.contains(position) {
            Some(Side::Right)
        } else {
            None
        }
    }

    /// The panel and what a click hit, when it was a tab or an arrow.
    pub fn tab_at(&self, column: u16, row: u16) -> Option<(Side, StripHit)> {
        let side = self.tab_strip_at(column, row)?;
        let tabs = &self.panel(side).tabs;
        let hit = strip_hit(&tabs.strip, column)?;
        match hit {
            StripHit::Item(index) if index >= tabs.list.len() => None,
            _ => Some((side, hit)),
        }
    }

    pub fn scroll_tab_strip(&mut self, side: Side, forward: bool) {
        let tabs = &mut self.panel_mut(side).tabs;
        tabs.strip.scroll(forward);
    }

    /// The panel's current state, as a tab to return to.
    pub(super) fn panel_as_tab(&self, side: Side) -> Tab {
        let panel = self.panel(side);
        let (dir, children, state, selected) = (&panel.dir, &panel.children, &panel.state, &panel.selected);
        let tabs = &self.panel(side).tabs;
        let shown = &tabs.list[tabs.active];
        Tab {
            dir: dir.clone(),
            cursor: state.selected().and_then(|index| children.get(index)).map(|item| item.name_os.clone()),
            selected: selected.clone(),
            back: shown.back.clone(),
            forward: shown.forward.clone(),
        }
    }

    /// Every tab directory of a panel, the shown one as it is now, and which
    /// that is - for the strip's labels and the session file.
    pub fn tab_dirs(&self, side: Side) -> (Vec<PathBuf>, usize) {
        let panel = self.panel(side);
        let (tabs, dir) = (&panel.tabs, &panel.dir);
        let mut dirs: Vec<PathBuf> = tabs.list.iter().map(|tab| tab.dir.clone()).collect();
        dirs[tabs.active] = dir.clone();
        (dirs, tabs.active)
    }

    /// Ctrl+T: a new tab in the active panel, beside the current one and in the
    /// same directory, cursor kept and nothing selected - the selection stays
    /// with the original tab.
    pub fn new_tab(&mut self) {
        let side = self.active_side;
        if self.panel_busy(side) {
            return;
        }
        let here = self.panel_as_tab(side);
        let tabs = &mut self.panel_mut(side).tabs;
        tabs.list[tabs.active] = here.clone();
        // Its own history, starting here.
        tabs.list.insert(
            tabs.active + 1,
            Tab {
                selected: HashSet::new(),
                back: Vec::new(),
                forward: Vec::new(),
                ..here
            },
        );
        tabs.active += 1;
        self.panel_mut(side).selected.clear()
    }

    /// Ctrl+W, or a middle click: close a tab. A panel's last tab stays, since
    /// a panel must show something. Closing the shown one moves to the next, or
    /// the previous at the end, as browsers do - unless that one's directory is
    /// unreadable, when the close is refused. Not while the panel is loading.
    pub fn close_tab(&mut self, side: Side, index: usize) {
        if self.panel_busy(side) {
            return;
        }
        let tabs = &mut self.panel_mut(side).tabs;
        if tabs.list.len() <= 1 || index >= tabs.list.len() {
            return;
        }
        let closed = tabs.list.remove(index);
        if index == tabs.active {
            tabs.active = index.min(tabs.list.len() - 1);
            self.show_tab(side, TabUndo::Reopen(index, closed));
        } else if index < tabs.active {
            tabs.active -= 1;
        }
    }

    /// Show another tab, leaving this one to return to. One with an unreadable
    /// directory is refused, and this one stays active: switching anyway left
    /// the panel showing its old directory under the other tab, which then took
    /// that directory over for good. Not while the panel is loading, for the
    /// same reason: it is not yet showing the tab it claims.
    pub fn select_tab(&mut self, side: Side, index: usize) {
        if self.panel_busy(side) {
            return;
        }
        let here = self.panel_as_tab(side);
        let tabs = &mut self.panel_mut(side).tabs;
        if index >= tabs.list.len() || index == tabs.active {
            return;
        }
        let previous = tabs.active;
        tabs.list[previous] = here;
        tabs.active = index;
        self.show_tab(side, TabUndo::Active(previous));
    }

    /// Ctrl+U, as in Midnight Commander: swap the panels, each with its tabs,
    /// cursors, selections and history, focus following its panel. Not while
    /// either is loading.
    pub fn swap_panels(&mut self) {
        if self.panel_busy(Side::Left) || self.panel_busy(Side::Right) {
            return;
        }
        // Everything goes with its panel - filter, git marks, watcher (which
        // reports by directory) - so nothing is reread.
        std::mem::swap(&mut self.left, &mut self.right);
        self.active_side = !self.active_side;
    }

    /// Alt+I, as in Midnight Commander: the other panel goes to the active
    /// one's directory, cursor on the same entry.
    pub fn same_dir_in_other_panel(&mut self) {
        let side = self.active_side;
        let here = self.panel_as_tab(side);
        self.open_dir(!side, here.dir, here.cursor.as_deref());
    }

    /// Ctrl+PageDown and Ctrl+PageUp: the next or previous tab in the active
    /// panel, wrapping around.
    pub fn cycle_tab(&mut self, forward: bool) {
        let side = self.active_side;
        let tabs = &mut self.panel_mut(side).tabs;
        let count = tabs.list.len();
        let next = if forward { (tabs.active + 1) % count } else { (tabs.active + count - 1) % count };
        self.select_tab(side, next);
    }

    /// Point the panel at the now-active tab. An unreadable directory is
    /// refused as anywhere else, leaving the panel and selection unchanged, and
    /// `undo` restores the tabs. A deleted directory is climbed out of as
    /// anywhere else, and its selection dropped.
    fn show_tab(&mut self, side: Side, undo: TabUndo) {
        let tabs = &mut self.panel_mut(side).tabs;
        let tab = tabs.list[tabs.active].clone();
        self.request_listing(side, tab.dir, true, tab.cursor, Some(TabSwitch { selected: tab.selected, undo }), Travel::Stay);
    }

    /// The mount a panel is on: the longest one containing its directory.
    pub fn current_mount(&self, side: Side) -> Option<usize> {
        let dir = &self.panel(side).dir;
        self.mounts
            .iter()
            .enumerate()
            .filter(|(_, mount)| dir.starts_with(&mount.path))
            .max_by_key(|(_, mount)| mount.path.as_os_str().len())
            .map(|(index, _)| index)
    }

    /// Start choosing a drive for a panel, highlighting its current one.
    pub fn open_drive_picker(&mut self, side: Side) {
        // Kept current by the watcher, so a just-plugged stick is already
        // there.
        if self.mounts.is_empty() {
            return;
        }
        let current = self.current_mount(side).unwrap_or(0);
        self.dialog = Some(Dialog::DrivePicker { side, index: current });
        // Into view, even if the strip was scrolled away.
        let strip = &mut self.drive_strips[side];
        strip.followed = None;
    }

    pub fn move_drive_picker(&mut self, forward: bool) {
        let count = self.mounts.len();
        if let Some(Dialog::DrivePicker { index, .. }) = &mut self.dialog
            && count > 0
        {
            *index = if forward { (*index + 1) % count } else { (*index + count - 1) % count };
        }
    }

    /// Take the highlighted drive; the panel jumps to its mount point.
    pub fn confirm_drive_picker(&mut self) {
        if let Some(Dialog::DrivePicker { side, index }) = self.dialog.take()
            && let Some(mount) = self.mounts.get(index)
        {
            let path = mount.path.clone();
            self.open_dir(side, path, None);
        }
    }
}
