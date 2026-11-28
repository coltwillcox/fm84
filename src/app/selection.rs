//! Quick search, selection, and background directory sizing.

use super::*;

/// A directory Space asked to size, walked on its own thread. Not a
/// TransferJob: nothing waits on it, so there is no popup and nothing blocks.
/// The panels keep working, and the Size column shows progress.
///
/// Off the UI thread because walking / or a large tree takes seconds, and on a
/// dead mount one read_dir can take forever.
pub struct DirSizing {
    pub path: PathBuf,
    /// Bytes found so far, for the Size column.
    pub found: u64,
    pub(super) cancel: Arc<AtomicBool>,
    updates: Receiver<SizeUpdate>,
}

enum SizeUpdate {
    Found(u64),
    /// None when cancelled.
    Finished(Result<Option<u64>, String>),
}

/// Whether quick search's lower-case `typed` matches `item`: its name starts
/// with it - its own name, in a flat view or fed list where entries are named
/// by relative path - or that path does.
fn quick_matches(item: &Item, typed: &str) -> bool {
    item.leaf().to_lowercase().starts_with(typed) || item.name_full.to_lowercase().starts_with(typed)
}

impl AppState {
    // Quick search.
    pub fn search_add_char(&mut self, c: char) {
        self.search_input.push(c);
        self.jump_to_first_match();
    }

    pub fn search_backspace(&mut self) {
        self.search_input.pop();
        if !self.search_input.is_empty() {
            self.jump_to_first_match();
        }
    }

    pub fn search_clear(&mut self) {
        self.search_input.clear();
    }

    pub fn jump_to_first_match(&mut self) {
        if self.search_input.is_empty() {
            return;
        }
        let search_lower = self.search_input.to_lowercase();
        let (children, state) = self.active_panel_mut();
        if let Some(index) = children.iter().position(|item| quick_matches(item, &search_lower)) {
            state.select(Some(index));
        }
    }

    pub fn jump_to_next_match(&mut self) {
        if self.search_input.is_empty() {
            return;
        }
        let search_lower = self.search_input.to_lowercase();
        let (children, state) = self.active_panel_mut();
        let current = state.selected().unwrap_or(0);
        let len = children.len();

        // Search forward from current+1, wrapping around.
        for offset in 1..=len {
            let i = (current + offset) % len;
            if quick_matches(&children[i], &search_lower) {
                state.select(Some(i));
                return;
            }
        }
    }

    pub fn jump_to_prev_match(&mut self) {
        if self.search_input.is_empty() {
            return;
        }
        let search_lower = self.search_input.to_lowercase();
        let (children, state) = self.active_panel_mut();
        let current = state.selected().unwrap_or(0);
        let len = children.len();

        // Search backward from current-1, wrapping around.
        for offset in 1..=len {
            let i = (current + len - offset) % len;
            if quick_matches(&children[i], &search_lower) {
                state.select(Some(i));
                return;
            }
        }
    }

    /// Returns (&children, &mut state) for the active panel.
    fn active_panel_mut(&mut self) -> (&[Item], &mut TableState) {
        let panel = self.panel_mut(self.active_side);
        (&panel.children, &mut panel.state)
    }

    /// + and - in a panel: ask for a pattern, starting from the last one.
    pub fn open_select_prompt(&mut self, select: bool) {
        let mut input = TextInput::new();
        input.set(self.recall.select_pattern.clone());
        self.dialog = Some(Dialog::Prompt(if select { PromptKind::Select } else { PromptKind::Deselect }, input));
    }

    /// Select or deselect every active-panel entry the pattern matches. No
    /// directory is sized: a pattern can take dozens at once, and Space sizes
    /// the one wanted.
    pub fn select_by(&mut self, glob: &crate::glob::Glob, select: bool) {
        let panel = self.panel_mut(self.active_side);
        let (children, selected) = (&panel.children, &mut panel.selected);
        for item in children.iter().filter(|item| !item.is_parent() && glob.matches(&item.name_full, item.is_dir)) {
            if select {
                selected.insert(item.name_os.clone());
            } else {
                selected.remove(&item.name_os);
            }
        }
    }

    /// The * key in a panel: invert the file selection. Directories stay as
    /// they are, as + leaves them unless asked: inverting a few files should
    /// not sweep every neighbouring tree into the next delete. Alt+* inverts
    /// them too.
    pub fn invert_selection(&mut self, with_dirs: bool) {
        let panel = self.panel_mut(self.active_side);
        let (children, selected) = (&panel.children, &mut panel.selected);
        for item in children.iter().filter(|item| (with_dirs || !item.is_dir) && !item.is_parent()) {
            if !selected.remove(&item.name_os) {
                selected.insert(item.name_os.clone());
            }
        }
    }

    pub fn toggle_selection(&mut self) {
        self.toggle_selection_inner(true);
    }

    pub fn toggle_selection_no_size(&mut self) {
        self.toggle_selection_inner(false);
    }

    fn toggle_selection_inner(&mut self, calculate_size: bool) {
        let mut to_size: Option<PathBuf> = None;

        {
            let panel = self.panel_mut(self.active_side);
            let (state, children, selected_set, current_dir) = (&mut panel.state, &panel.children, &mut panel.selected, &panel.dir);

            if let Some(index) = state.selected() {
                if index < children.len() && !children[index].is_parent() {
                    let item = &children[index];

                    if !selected_set.remove(&item.name_os) {
                        selected_set.insert(item.name_os.clone());

                        // Not through a link, for the reason size_all_dirs
                        // skips them.
                        if calculate_size && item.is_dir && !item.is_symlink {
                            to_size = Some(item.path_in(current_dir));
                        }
                    }
                }

                // Move to the next item.
                let len = children.len();
                if len > 0 {
                    state.select(Some((index + 1).min(len - 1)));
                }
            }
        }

        if let Some(path) = to_size {
            self.start_dir_size(path);
        }
    }

    /// Size a directory - next, ahead of waiting ones, since it was asked for
    /// alone - unless already under way.
    pub fn start_dir_size(&mut self, path: PathBuf) {
        if self.workers.dir_sizing.iter().any(|sizing| sizing.path == path) {
            return;
        }
        self.workers.dir_size_queue.retain(|queued| *queued != path);
        self.workers.dir_size_queue.push_front(path);
        self.start_queued_sizes();
    }

    /// Alt+Shift+Enter, as in Total Commander: size every directory in the
    /// active panel, recounting earlier ones. Links to directories are skipped:
    /// one to / or a slow mount would walk all of it. They run top to bottom, a
    /// few at once, each showing in the Size column as counted - and in the
    /// space map, which this turns on.
    pub fn size_all_dirs(&mut self) {
        let side = self.active_side;
        self.panel_mut(side).space_map = Some(self.panel(side).dir.clone());
        let panel = self.panel(side);
        let (children, dir) = (&panel.children, &panel.dir);
        let paths: Vec<PathBuf> = children.iter().filter(|item| item.is_dir && !item.is_symlink && !item.is_parent()).map(|item| item.path_in(dir)).collect();
        for path in paths {
            if !self.workers.dir_sizing.iter().any(|sizing| sizing.path == path) && !self.workers.dir_size_queue.contains(&path) {
                self.workers.dir_size_queue.push_back(path);
            }
        }
        self.start_queued_sizes();
    }

    /// Start waiting ones, as far as workers are free.
    fn start_queued_sizes(&mut self) {
        while self.workers.dir_sizing.len() < crate::constants::SIZE_WORKERS
            && let Some(path) = self.workers.dir_size_queue.pop_front()
        {
            self.spawn_dir_size(path);
        }
    }

    /// Size a directory on its own thread.
    fn spawn_dir_size(&mut self, path: PathBuf) {
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, updates) = mpsc::channel();
        let (worker_path, worker_cancel) = (path.clone(), Arc::clone(&cancel));
        std::thread::spawn(move || {
            let (mut found, mut reported) = (0, Instant::now());
            let result = crate::fs_ops::walk_dir_size(&worker_path, &worker_cancel, &mut |bytes| {
                found += bytes;
                if reported.elapsed() >= crate::constants::SIZE_PROGRESS_INTERVAL {
                    reported = Instant::now();
                    let _ = sender.send(SizeUpdate::Found(found));
                }
            });
            let _ = sender.send(SizeUpdate::Finished(result.map_err(|e| e.to_string())));
        });
        self.workers.dir_sizing.push(DirSizing { path, found: 0, cancel, updates });
    }

    /// Take what the sizing threads sent since the last frame, keeping finished
    /// sizes.
    pub fn poll_dir_sizes(&mut self) {
        let mut finished = Vec::new();
        self.workers.dir_sizing.retain_mut(|sizing| {
            loop {
                match sizing.updates.try_recv() {
                    Ok(SizeUpdate::Found(found)) => sizing.found = found,
                    Ok(SizeUpdate::Finished(result)) => {
                        finished.push((sizing.path.clone(), result));
                        break false;
                    }
                    Err(TryRecvError::Empty) => break true,
                    // Gone without a word, which only happens on a panic.
                    Err(TryRecvError::Disconnected) => break false,
                }
            }
        });

        for (path, result) in finished {
            match result {
                Ok(Some(size)) => {
                    self.dir_sizes.insert(path, size);
                }
                Ok(None) => {}
                Err(e) => self.display_error(t!("Cannot calculate size: {e}", e)),
            }
        }
        if self.dir_sizes.len() > crate::constants::SIZES_KEPT {
            let (left, right) = (self.left.dir.clone(), self.right.dir.clone());
            self.dir_sizes.retain(|path, _| path.parent().is_some_and(|parent| parent == left || parent == right));
        }
        // Workers freed for what is waiting.
        self.start_queued_sizes();
    }

    /// Stop all sizing. Each thread checks between entries; one stuck on a dead
    /// mount is abandoned, and its result never read.
    pub fn cancel_dir_sizes(&mut self) {
        self.workers.dir_size_queue.clear();
        for sizing in self.workers.dir_sizing.drain(..) {
            sizing.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// A panel left `dir`: stop sizing inside it, running or waiting, since
    /// nothing shows it - unless the other panel does. Otherwise
    /// Alt+Shift+Enter in / and a step elsewhere walked the whole disk unseen,
    /// with Esc in a panel the only way to stop it.
    pub(super) fn forget_sizes_in(&mut self, dir: &Path) {
        if self.left.dir == dir || self.right.dir == dir {
            return;
        }
        let inside = |path: &Path| path.parent() == Some(dir);
        self.workers.dir_size_queue.retain(|path| !inside(path));
        self.workers.dir_sizing.retain(|sizing| {
            let stop = inside(&sizing.path);
            if stop {
                sizing.cancel.store(true, Ordering::Relaxed);
            }
            !stop
        });
        self.start_queued_sizes();
    }

    /// The running total of a directory being sized - nothing yet for one
    /// waiting.
    pub fn dir_size_so_far(&self, path: &Path) -> Option<u64> {
        let waiting = || self.workers.dir_size_queue.iter().any(|queued| queued == path).then_some(0);
        self.workers.dir_sizing.iter().find(|sizing| sizing.path == path).map(|sizing| sizing.found).or_else(waiting)
    }

    pub fn clear_active_selections(&mut self) {
        self.panel_mut(self.active_side).selected.clear();
    }
}
