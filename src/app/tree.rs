//! Alt+F10: a panel turned into its drive's directory tree, as ncd drew it on
//! DOS - opened down to the panel's directory, with Right and Left opening and
//! closing directories. Enter moves the other panel to the directory under the
//! cursor, and the tree stays; Esc or Alt+F10 again returns to listing files,
//! in that directory.
//!
//! Each directory's children are read when it is first opened, on a thread
//! waited for only as long as a listing: a dead mount shows as loading, and
//! blocks nothing else.

use super::*;
use std::ffi::OsString;
use std::io;

/// How far a tree directory has been read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeMark {
    /// Not read yet, so whether it has children is unknown.
    Unread,
    /// Being read.
    Reading,
    /// Read, with subdirectories: open or closed.
    Open,
    Closed,
    /// Read, with none - or unreadable.
    Empty,
}

/// The most directories `*` reads.
pub const TREE_OPEN_MAX: usize = 5000;

/// What `*` read for `side`'s tree: each directory and its children; `capped`
/// when it stopped at TREE_OPEN_MAX.
#[derive(Debug)]
pub struct TreeFound {
    pub side: Side,
    pub read: Vec<(PathBuf, Vec<OsString>)>,
    pub capped: bool,
}

/// The filesystem a path is on, to keep `*` on the one it started on.
#[cfg(unix)]
fn device(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).ok().map(|metadata| metadata.dev())
}

#[cfg(not(unix))]
fn device(_path: &Path) -> Option<u64> {
    None
}

/// The worker behind `*`: every directory under `start`, counted as it goes,
/// its findings sent whether finished or stopped. Archives have no links to
/// directories, nor other filesystems.
fn run_open_tree(side: Side, start: PathBuf, archive: Option<PathBuf>, options: crate::options::Options, mut progress: JobProgress<'_>) {
    let disk = device(&start);
    let mut read = Vec::new();
    let mut stack = vec![start];
    let (mut capped, mut stopped) = (false, false);
    while let Some(dir) = stack.pop() {
        if read.len() >= TREE_OPEN_MAX {
            capped = true;
            break;
        }
        if !progress.step(Step::Starting(&dir)) {
            stopped = true;
            break;
        }
        let dirs = tree_dirs(&dir, archive.as_deref(), &options).unwrap_or_default();
        for name in &dirs {
            let below = dir.join(name);
            let link = std::fs::symlink_metadata(&below).is_ok_and(|metadata| metadata.file_type().is_symlink());
            if archive.is_some() || (!link && device(&below) == disk) {
                stack.push(below);
            }
        }
        read.push((dir, dirs));
        progress.step(Step::Advanced(1));
    }
    let _ = progress.updates.send(JobUpdate::Tree(TreeFound { side, read, capped }));
    progress.finish(Ok(if stopped { Transfer::Cancelled } else { Transfer::Done }));
}

/// One tree row as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub path: PathBuf,
    /// Per level down to it, whether that level's directory is its parent's
    /// last - which decides where the lines run. Empty for the root.
    pub last: Vec<bool>,
    pub mark: TreeMark,
}

/// The directories in `dir`, for the tree: from disk - or, for a tree inside an
/// archive, git commit or the trash, from its index.
fn tree_dirs(dir: &Path, archive: Option<&Path>, options: &crate::options::Options) -> io::Result<Vec<OsString>> {
    let Some(archive) = archive else {
        return crate::fs_ops::list_subdirs(dir, options);
    };
    let Ok(inner) = dir.strip_prefix(archive) else { return Ok(Vec::new()) };
    let index = crate::archive::index(archive)?;
    let mut names: Vec<OsString> = index
        .children(inner)
        .filter(|entry| entry.kind == crate::archive::EntryKind::Dir)
        .map(|entry| entry.name().to_os_string())
        .filter(|name| options.show_hidden || !crate::fs_ops::is_hidden(&name.to_string_lossy(), None))
        .collect();
    crate::fs_ops::sort_dir_names(&mut names, options);
    Ok(names)
}

/// A panel's tree.
pub struct Tree {
    /// The tree's top: the drive's root, or the containing archive.
    pub root: PathBuf,
    /// The archive, git commit or trash the tree is of, if any.
    archive: Option<PathBuf>,
    /// Each directory read so far, with its subdirectories by name.
    children: HashMap<PathBuf, Vec<OsString>>,
    /// Directories still being read.
    pending: HashMap<PathBuf, Receiver<io::Result<Vec<OsString>>>>,
    /// What is open, being reread after a job or Ctrl+R: all on one thread,
    /// each taken in as it arrives, the old view shown meanwhile.
    batch: Option<Receiver<(PathBuf, Vec<OsString>)>>,
    /// The opened ones.
    expanded: HashSet<PathBuf>,
    /// The visible rows, top to bottom, rebuilt whenever that changes.
    pub rows: Vec<TreeRow>,
    pub cursor: usize,
}

impl Tree {
    fn mark(&self, path: &Path) -> TreeMark {
        match self.children.get(path) {
            _ if self.pending.contains_key(path) && !self.children.contains_key(path) => TreeMark::Reading,
            None => TreeMark::Unread,
            Some(dirs) if dirs.is_empty() => TreeMark::Empty,
            Some(_) if self.expanded.contains(path) => TreeMark::Open,
            Some(_) => TreeMark::Closed,
        }
    }

    /// Rebuild the rows from the root through what is open, keeping the cursor
    /// on its directory - or, if hidden, on the nearest visible ancestor.
    fn rebuild(&mut self) {
        let at = self.rows.get(self.cursor).map(|row| row.path.clone());
        let mut rows = Vec::new();
        let mut stack = vec![(self.root.clone(), Vec::new())];
        while let Some((path, last)) = stack.pop() {
            let mark = self.mark(&path);
            if mark == TreeMark::Open
                && let Some(dirs) = self.children.get(&path)
            {
                // Pushed in reverse, to pop in order.
                for (index, name) in dirs.iter().enumerate().rev() {
                    let mut below = last.clone();
                    below.push(index + 1 == dirs.len());
                    stack.push((path.join(name), below));
                }
            }
            rows.push(TreeRow { path, last, mark });
        }
        self.rows = rows;
        self.cursor = at.and_then(|at| at.ancestors().find_map(|above| self.rows.iter().position(|row| row.path == above))).unwrap_or(0).min(self.rows.len().saturating_sub(1));
    }

    /// Take in what was read since, rebuilding the rows if anything was. A
    /// failed read counts as empty.
    fn poll(&mut self) -> bool {
        let mut done: Vec<(PathBuf, Vec<OsString>)> = Vec::new();
        if let Some(batch) = &self.batch {
            loop {
                match batch.try_recv() {
                    Ok(read) => done.push(read),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.batch = None;
                        break;
                    }
                }
            }
        }
        let read: Vec<(PathBuf, Vec<OsString>)> = self
            .pending
            .iter()
            .filter_map(|(path, answer)| match answer.try_recv() {
                Ok(read) => Some((path.clone(), read.unwrap_or_default())),
                Err(mpsc::TryRecvError::Disconnected) => Some((path.clone(), Vec::new())),
                Err(mpsc::TryRecvError::Empty) => None,
            })
            .collect();
        for (path, _) in &read {
            self.pending.remove(path);
        }
        done.extend(read);
        for (path, dirs) in &done {
            self.children.insert(path.clone(), dirs.clone());
        }
        if !done.is_empty() {
            self.rebuild();
        }
        !done.is_empty()
    }
}

impl AppState {
    /// Read `dir`'s subdirectories for `side`'s tree, waiting as long as for a
    /// listing. One already being read is left to arrive.
    fn read_tree_dir(&mut self, side: Side, dir: PathBuf) {
        let (wait, options) = (self.workers.listing_wait, self.options.clone());
        let Some(tree) = self.panel_mut(side).tree.as_mut() else { return };
        if tree.pending.contains_key(&dir) {
            return;
        }
        let (sender, answer) = mpsc::channel();
        let (read, archive) = (dir.clone(), tree.archive.clone());
        std::thread::spawn(move || {
            let _ = sender.send(tree_dirs(&read, archive.as_deref(), &options));
        });
        match answer.recv_timeout(wait) {
            Ok(dirs) => {
                tree.children.insert(dir, dirs.unwrap_or_default());
            }
            Err(_) => {
                tree.pending.insert(dir, answer);
            }
        }
    }

    /// Alt+F10: show the active panel as its drive's tree - or, inside an
    /// archive, git commit or the trash, as that one's - opened down to its
    /// directory with the cursor there; or, already a tree, back to listing
    /// files in the directory under the cursor.
    pub fn toggle_tree(&mut self) {
        let side = self.active_side;
        if let Some(tree) = self.panel_mut(side).tree.take() {
            self.search_input.clear();
            if let Some(row) = tree.rows.get(tree.cursor) {
                self.open_dir(side, row.path.clone(), None);
            }
            return;
        }
        // Inside an archive, the tree is the archive's, from its top; and the
        // panel stays inside, so the F-keys work as they do there.
        let archive = self.panel_archive(side).cloned();
        let dir = self.panel(side).dir.clone();
        let root = match &archive {
            Some(archive) => archive.clone(),
            None => dir.ancestors().last().unwrap_or(&dir).to_path_buf(),
        };
        let chain: Vec<PathBuf> = dir.ancestors().take_while(|above| above.starts_with(&root)).map(Path::to_path_buf).collect::<Vec<_>>().into_iter().rev().collect();
        self.search_input.clear();
        self.panel_mut(side).tree = Some(Tree {
            root,
            children: HashMap::new(),
            pending: HashMap::new(),
            batch: None,
            archive,
            expanded: chain.iter().cloned().collect(),
            rows: Vec::new(),
            cursor: 0,
        });
        for dir in chain.iter().cloned() {
            self.read_tree_dir(side, dir);
        }
        if let Some(tree) = self.panel_mut(side).tree.as_mut() {
            tree.rebuild();
            tree.cursor = tree.rows.iter().position(|row| row.path == dir).unwrap_or(0);
        }
    }

    /// Take in what the trees read since the last frame.
    pub fn poll_trees(&mut self) {
        for side in Side::BOTH {
            if let Some(tree) = self.panel_mut(side).tree.as_mut() {
                tree.poll();
            }
        }
    }

    /// Reread what `side`'s tree has open - after a job, or Ctrl+R - on its own
    /// thread, keeping the old view until each returns. Nothing waits for it:
    /// after `*` that can be thousands.
    pub fn reread_tree(&mut self, side: Side) {
        let options = self.options.clone();
        let Some(tree) = self.panel_mut(side).tree.as_mut() else { return };
        let open: Vec<PathBuf> = tree.rows.iter().filter(|row| row.mark == TreeMark::Open).map(|row| row.path.clone()).collect();
        let (sender, answer) = mpsc::channel();
        let archive = tree.archive.clone();
        std::thread::spawn(move || {
            for dir in open {
                let read = tree_dirs(&dir, archive.as_deref(), &options).unwrap_or_default();
                if sender.send((dir, read)).is_err() {
                    return;
                }
            }
        });
        tree.batch = Some(answer);
    }

    /// A click on row `index` of `side`'s tree: the cursor there, the panel
    /// active - and on the row's mark, the directory opened or closed; twice,
    /// Enter.
    pub fn tree_click(&mut self, side: Side, index: usize, on_mark: bool, double: bool) {
        self.active_side = side;
        self.search_input.clear();
        let Some(tree) = self.tree_mut() else { return };
        if index >= tree.rows.len() {
            return;
        }
        tree.cursor = index;
        if double {
            return self.tree_enter();
        }
        if on_mark {
            match tree.rows[index].mark {
                TreeMark::Open => self.tree_collapse(),
                TreeMark::Closed | TreeMark::Unread => self.tree_expand(),
                TreeMark::Reading | TreeMark::Empty => {}
            }
        }
    }

    /// A row's name for quick search: the root by its path.
    fn row_name(row: &TreeRow) -> String {
        match row.path.file_name() {
            Some(name) if !row.last.is_empty() => name.to_string_lossy().to_lowercase(),
            _ => row.path.to_string_lossy().to_lowercase(),
        }
    }

    /// The next visible row from the cursor - including itself when `from_here` -
    /// whose name starts with the typed text, wrapping around.
    fn tree_match(&self, forward: bool, from_here: bool) -> Option<usize> {
        let tree = self.panel(self.active_side).tree.as_ref()?;
        let typed = self.search_input.to_lowercase();
        let count = tree.rows.len();
        if count == 0 {
            return None;
        }
        let skip = usize::from(!from_here);
        (0..count)
            .map(|step| {
                let step = step + skip;
                if forward { (tree.cursor + step) % count } else { (tree.cursor + count * 2 - step) % count }
            })
            .find(|&index| Self::row_name(&tree.rows[index]).starts_with(&typed))
    }

    /// A letter typed in the tree: move to the first visible directory from
    /// here whose name starts with everything typed. A letter matching none is
    /// ignored.
    pub fn tree_search_add(&mut self, c: char) {
        self.search_input.push(c);
        match self.tree_match(true, true) {
            Some(index) => {
                if let Some(tree) = self.tree_mut() {
                    tree.cursor = index;
                }
            }
            None => {
                self.search_input.pop();
            }
        }
    }

    pub fn tree_search_back(&mut self) {
        self.search_input.pop();
    }

    /// Down or Up while typing: the next visible match that way.
    pub fn tree_search_next(&mut self, forward: bool) {
        if let Some(index) = self.tree_match(forward, false)
            && let Some(tree) = self.tree_mut()
        {
            tree.cursor = index;
        }
    }

    /// `*`: read and open everything under the cursor's directory as a job -
    /// Esc stops it, keeping what it reached. Links to directories are not
    /// followed, nor other filesystems mounted below, and it stops at
    /// TREE_OPEN_MAX: under `/` it would read the whole disk and every network
    /// mount on it.
    pub fn tree_open_all(&mut self) {
        let side = self.active_side;
        let Some(start) = self.panel(side).tree.as_ref().and_then(|tree| tree.rows.get(tree.cursor)).map(|row| row.path.clone()) else {
            return;
        };
        let options = self.options.clone();
        let archive = self.panel(side).tree.as_ref().and_then(|tree| tree.archive.clone());
        self.start_job(TransferKind::Tree, Clashes::Ask, move |progress| run_open_tree(side, start, archive, options, progress));
    }

    /// Take what `*` read into `side`'s tree, opening each directory that has
    /// children.
    pub(super) fn take_tree(&mut self, found: TreeFound) {
        let TreeFound { side, read, capped } = found;
        if let Some(tree) = self.panel_mut(side).tree.as_mut() {
            for (dir, dirs) in read {
                if !dirs.is_empty() {
                    tree.expanded.insert(dir.clone());
                }
                tree.children.insert(dir, dirs);
            }
            tree.rebuild();
        }
        if capped {
            self.find_note = Some(t!("Opened the first {count} directories", count = TREE_OPEN_MAX));
        }
    }

    /// The directory under `side`'s tree cursor, when showing its tree.
    pub fn tree_cursor(&self, side: Side) -> Option<PathBuf> {
        let tree = self.panel(side).tree.as_ref()?;
        tree.rows.get(tree.cursor).map(|row| row.path.clone())
    }

    /// The top of `side`'s tree, which the F-keys leave alone: the drive's
    /// root, or the whole archive it shows.
    pub fn tree_top(&self, side: Side) -> Option<&Path> {
        self.panel(side).tree.as_ref().map(|tree| tree.root.as_path())
    }

    /// Show the just-created `path` in the active panel's tree: its parent
    /// reread and opened, the cursor on it.
    pub fn tree_reveal(&mut self, path: PathBuf) {
        let side = self.active_side;
        let Some(parent) = path.parent().map(Path::to_path_buf) else { return };
        // Read afresh, not left to an older read still arriving.
        if let Some(tree) = self.tree_mut() {
            tree.pending.remove(&parent);
            tree.expanded.insert(parent.clone());
        }
        self.read_tree_dir(side, parent);
        if let Some(tree) = self.tree_mut() {
            tree.rebuild();
            if let Some(index) = tree.rows.iter().position(|row| row.path == path) {
                tree.cursor = index;
            }
        }
    }

    fn tree_mut(&mut self) -> Option<&mut Tree> {
        let side = self.active_side;
        self.panel_mut(side).tree.as_mut()
    }

    /// Move the cursor by `step` rows, stopping at either end.
    pub fn tree_move(&mut self, step: isize) {
        if let Some(tree) = self.tree_mut() {
            tree.cursor = tree.cursor.saturating_add_signed(step).min(tree.rows.len().saturating_sub(1));
        }
    }

    /// Right: open the directory under the cursor, reading it first if needed -
    /// or, if already open, move into it.
    pub fn tree_expand(&mut self) {
        let side = self.active_side;
        let Some(tree) = self.tree_mut() else { return };
        let Some(row) = tree.rows.get(tree.cursor).cloned() else { return };
        match row.mark {
            TreeMark::Open => tree.cursor = (tree.cursor + 1).min(tree.rows.len() - 1),
            TreeMark::Empty | TreeMark::Reading => {}
            TreeMark::Closed => {
                tree.expanded.insert(row.path);
                tree.rebuild();
            }
            TreeMark::Unread => {
                tree.expanded.insert(row.path.clone());
                self.read_tree_dir(side, row.path);
                if let Some(tree) = self.tree_mut() {
                    tree.rebuild();
                }
            }
        }
    }

    /// Left: close the directory under the cursor - or, if already closed, move
    /// up to its parent.
    pub fn tree_collapse(&mut self) {
        let Some(tree) = self.tree_mut() else { return };
        let Some(row) = tree.rows.get(tree.cursor).cloned() else { return };
        if row.mark == TreeMark::Open {
            tree.expanded.remove(&row.path);
            tree.rebuild();
        } else if let Some(parent) = row.path.parent() {
            tree.cursor = tree.rows.iter().position(|row| row.path == parent).unwrap_or(tree.cursor);
        }
    }

    /// Enter: move the other panel to the directory under the cursor, leaving
    /// the tree as it is.
    pub fn tree_enter(&mut self) {
        let side = self.active_side;
        let Some(path) = self.panel(side).tree.as_ref().and_then(|tree| tree.rows.get(tree.cursor)).map(|row| row.path.clone()) else {
            return;
        };
        self.open_dir(!side, path, None);
    }
}
