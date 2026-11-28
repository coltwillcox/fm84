//! Alt+D: duplicate files. Grouped by size first, which is free, and only
//! shared sizes are read and compared by checksum. The groups go to the panel
//! as Find files feeds it, all but the first of each selected, ready for F8.

use super::*;
use crate::checksum::{Algorithm, hash_file};

/// A duplicate search's results: under `base`, groups of files with the same
/// content, the one to keep first.
#[derive(Debug)]
pub struct Duplicates {
    pub base: PathBuf,
    pub groups: Vec<Vec<PathBuf>>,
}

impl AppState {
    /// Alt+D: search the selection, or the whole active directory, for
    /// duplicates as a job.
    pub fn find_duplicates(&mut self) {
        let side = self.active_side;
        if self.refuse_in_archive(side) {
            return;
        }
        let panel = self.panel(side);
        let base = self.panel_dir(side);
        let sources: Vec<PathBuf> = if panel.selected.is_empty() {
            vec![base.clone()]
        } else {
            panel.children.iter().filter(|item| panel.selected.contains(&item.name_os)).map(|item| item.path_in(&panel.dir)).collect()
        };
        self.start_job(TransferKind::Duplicates, Clashes::Ask, move |progress| run_duplicates(sources, base, progress));
    }

    /// The groups, in the active panel, all but each first selected.
    pub(super) fn feed_duplicates(&mut self, found: Duplicates) {
        let Duplicates { base, groups } = found;
        let relative = |path: &PathBuf| path.strip_prefix(&base).map(Path::to_path_buf).ok();
        let feed: Vec<(PathBuf, bool)> = groups.iter().flatten().filter_map(relative).map(|path| (path, false)).collect();
        let Some((first, _)) = feed.first() else {
            self.find_note = Some(t!("No duplicates found").to_string());
            return;
        };
        let first = first.clone().into_os_string();
        let side = self.active_side;
        let panel = self.panel_mut(side);
        panel.flat = Some(Flat {
            dir: base.clone(),
            feed: Some(Arc::new(feed)),
            kind: FeedKind::Found,
        });
        // Before the listing, which keeps what it finds of them.
        panel.selected = groups.iter().flat_map(|group| group.iter().skip(1)).filter_map(relative).map(PathBuf::into_os_string).collect();
        if self.panel_dir(side) == base {
            self.reload_panel(side, Some(&first));
        } else {
            self.open_dir(side, base, Some(&first));
        }
    }
}

/// True for a file's first name met - a hard-linked file counts once, as its
/// disk space does: for the dossier and the ghost hunt. Only multi-name files
/// are remembered, keeping a large walk small; the duplicate walk, which must
/// never meet a file twice by any route, uses first_meeting.
#[cfg(unix)]
pub(super) fn first_name(metadata: &std::fs::Metadata, seen: &mut HashSet<(u64, u64)>) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.nlink() < 2 || seen.insert((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
pub(super) fn first_name(_metadata: &std::fs::Metadata, _seen: &mut HashSet<(u64, u64)>) -> bool {
    true
}

/// Every file the duplicate walk met, however reached: by device and inode on
/// Unix, by path elsewhere.
#[cfg(unix)]
type Met = HashSet<(u64, u64)>;
#[cfg(not(unix))]
type Met = HashSet<PathBuf>;

/// True the first time the walk meets a file - not only a second hard-link
/// name, but the same path again (chosen in Find's list and inside a directory
/// chosen beside it) or the same file under a bind mount. Met twice, it would
/// duplicate itself, and one copy would be selected for deleting - the only
/// copy.
#[cfg(unix)]
fn first_meeting(_path: &Path, metadata: &std::fs::Metadata, met: &mut Met) -> bool {
    use std::os::unix::fs::MetadataExt;
    met.insert((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn first_meeting(path: &Path, _metadata: &std::fs::Metadata, met: &mut Met) -> bool {
    met.insert(path.to_path_buf())
}

/// Of files by size, those whose size another shares: only they can be
/// duplicates.
pub(super) fn shared_sizes(by_size: HashMap<u64, Vec<PathBuf>>) -> Vec<(u64, Vec<PathBuf>)> {
    by_size.into_iter().filter(|(_, paths)| paths.len() > 1).collect()
}

/// The bytes reading all of `sizes` takes, for the bar.
pub(super) fn bytes_to_read(sizes: &[(u64, Vec<PathBuf>)]) -> u64 {
    sizes.iter().map(|(size, paths)| size.saturating_mul(paths.len() as u64)).fold(0, u64::saturating_add)
}

/// The files among `sizes` with the same content as another, grouped by
/// checksum. None when the job was stopped. Unreadable ones are left out and
/// counted as skipped.
pub(super) fn same_content(sizes: Vec<(u64, Vec<PathBuf>)>, progress: &mut JobProgress<'_>) -> Option<Vec<Vec<PathBuf>>> {
    let mut groups = Vec::new();
    for (_, paths) in sizes {
        let mut by_sum: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for path in paths {
            if !progress.step(Step::Starting(&path)) {
                return None;
            }
            match hash_file(&path, Algorithm::Sha256, progress) {
                Ok(Some(sum)) => by_sum.entry(sum).or_default().push(path),
                Ok(None) => return None,
                Err(_) => {
                    let _ = progress.updates.send(JobUpdate::Skipped);
                }
            }
        }
        groups.extend(by_sum.into_values().filter(|group| group.len() > 1));
    }
    Some(groups)
}

/// The worker behind Alt+D. The walk is not counted; the reading counts the
/// bytes of every file whose size is shared. Unreadable ones are left out and
/// reported at the end.
fn run_duplicates(sources: Vec<PathBuf>, base: PathBuf, mut progress: JobProgress<'_>) {
    // Every regular file by size. Links are left out, as are their targets as
    // separate files: deleting a target would leave the link dangling. Empty
    // files are all alike and take no space.
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut met = Met::new();
    let mut stack = sources;
    while let Some(path) = stack.pop() {
        let Ok(metadata) = path.symlink_metadata() else { continue };
        if metadata.is_dir() {
            if !progress.step(Step::Starting(&path)) {
                return progress.finish(Ok(Transfer::Cancelled));
            }
            match std::fs::read_dir(&path) {
                Ok(entries) => stack.extend(entries.flatten().map(|entry| entry.path())),
                Err(_) => {
                    let _ = progress.updates.send(JobUpdate::Skipped);
                }
            }
        } else if metadata.is_file() && metadata.len() > 0 && first_meeting(&path, &metadata, &mut met) {
            by_size.entry(metadata.len()).or_default().push(path);
        }
    }

    let sizes = shared_sizes(by_size);
    let _ = progress.updates.send(JobUpdate::Total(bytes_to_read(&sizes)));
    let Some(mut groups) = same_content(sizes, &mut progress) else {
        return progress.finish(Ok(Transfer::Cancelled));
    };
    // The one kept is the shallowest, then the first by name; groups ordered by
    // their first file.
    for group in &mut groups {
        group.sort_by(|a, b| a.components().count().cmp(&b.components().count()).then_with(|| a.cmp(b)));
    }
    groups.sort();
    let _ = progress.updates.send(JobUpdate::Duplicates(Duplicates { base, groups }));
    progress.finish(Ok(Transfer::Done));
}
