//! Ctrl+Z in the panels: undo the last rename, move, copy or trash. Each job
//! journals what it actually did, and undo replays that step by step, refusing
//! any step whose target has changed since - so undoing a copy never deletes
//! later work.

use super::*;
use std::io::Error;

/// Jobs kept to undo; the oldest are dropped first.
const JOURNAL_LENGTH: usize = 32;

/// An entry's state when a job left it, to detect later changes. Undoing a
/// rename or move only puts it back, so the entry itself is enough; undoing a
/// copy deletes it, so a copied directory is summarised recursively.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    kind: Kind,
    len: u64,
    modified: Option<SystemTime>,
    /// The inode, where there is one: another entry under the same name is not
    /// the one the job left.
    id: Option<(u64, u64)>,
    /// For a summarised directory: its entry count, bytes, and latest change.
    inside: Option<(u64, u64, Option<SystemTime>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    File,
    Dir,
    Link,
    Other,
}

impl Mark {
    /// `path` now, links not followed; None if missing. `deep` also summarises
    /// a directory's contents.
    pub fn of(path: &Path, deep: bool) -> Option<Mark> {
        let metadata = std::fs::symlink_metadata(path).ok()?;
        let file_type = metadata.file_type();
        let kind = if file_type.is_symlink() {
            Kind::Link
        } else if file_type.is_dir() {
            Kind::Dir
        } else if file_type.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        #[cfg(unix)]
        let id = {
            use std::os::unix::fs::MetadataExt;
            Some((metadata.dev(), metadata.ino()))
        };
        #[cfg(not(unix))]
        let id = None;
        let inside = (deep && kind == Kind::Dir).then(|| {
            let mut sum = (0, 0, None);
            sum_up(path, &mut sum);
            sum
        });
        Some(Mark {
            kind,
            len: metadata.len(),
            modified: metadata.modified().ok(),
            id,
            inside,
        })
    }

    fn is_dir(&self) -> bool {
        self.kind == Kind::Dir
    }

    /// Whether `now` is the entry this was taken of, whatever was done to it
    /// since: same kind and inode. Without inodes, size and time are all there
    /// is, and must be unchanged.
    fn same_entry(&self, now: &Mark) -> bool {
        match (self.id, now.id) {
            (Some(was), Some(is)) => self.kind == now.kind && was == is,
            _ => self == now,
        }
    }
}

/// Every entry under `dir`, counted, bytes summed and latest time kept, links
/// not followed.
fn sum_up(dir: &Path, sum: &mut (u64, u64, Option<SystemTime>)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(metadata) = entry.path().symlink_metadata() else {
            continue;
        };
        sum.0 += 1;
        if metadata.is_file() {
            sum.1 += metadata.len();
        }
        if let Ok(modified) = metadata.modified() {
            sum.2 = sum.2.max(Some(modified));
        }
        if metadata.is_dir() {
            sum_up(&entry.path(), sum);
        }
    }
}

/// One thing a job did, and how to undo it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// Renamed or moved from `from` to `to`, left there as `mark`. Undone by
    /// moving it back.
    Moved { from: PathBuf, to: PathBuf, mark: Mark },
    /// Copied to `to`, where nothing was. Undone by deleting the copy.
    Copied { to: PathBuf, mark: Mark },
    /// Trashed from `from`, no earlier than `since` (in the trash's seconds).
    /// Undone by restoring it.
    Trashed { from: PathBuf, since: i64 },
    /// A folder made for what was moved into it. Undone by removing it, only
    /// if empty.
    MadeDir { path: PathBuf },
}

/// A journal entry's job kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoKind {
    /// F2, on one name or several: undone together, since chains and swaps need
    /// scratch names to reverse.
    Rename,
    Copy,
    Move,
    Trash,
    /// Ctrl+E: trash deletes, renames and copies, in that order.
    Edit,
}

/// One job's journal, in the order things were done.
#[derive(Clone, Debug)]
pub struct Undo {
    pub kind: UndoKind,
    pub steps: Vec<Done>,
}

impl AppState {
    /// Journal a job's steps for undo, if it did anything.
    pub(super) fn journal(&mut self, kind: UndoKind, steps: Vec<Done>) {
        if steps.is_empty() {
            return;
        }
        if self.undo.len() == JOURNAL_LENGTH {
            self.undo.remove(0);
        }
        self.undo.push(Undo { kind, steps });
    }

    /// Ctrl+Z: undo the last job, as a job of its own.
    pub fn undo_last(&mut self) {
        let Some(undo) = self.undo.pop() else {
            self.find_note = Some(t!("Nothing to undo").to_string());
            return;
        };
        self.start_job(TransferKind::Undo, Clashes::Ask, move |progress| run_undo(undo, progress));
    }
}

/// Seconds since the epoch, as the trash dates items.
pub(super) fn now_seconds() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

/// Passes a report on with every amount zeroed: undo counts steps, while a move
/// back or deleted copy would count bytes or entries.
pub(super) struct InSteps<'a, 'b>(pub(super) &'a mut (dyn Progress + 'b));

impl Progress for InSteps<'_, '_> {
    fn step(&mut self, step: Step<'_>) -> bool {
        match step {
            Step::Advanced(_) => self.0.step(Step::Advanced(0)),
            starting => self.0.step(starting),
        }
    }

    fn failed(&mut self, path: &Path, error: &Error) -> Reply {
        self.0.failed(path, error)
    }

    fn exists(&mut self, source: &Path, dest: &Path) -> Clash {
        self.0.exists(source, dest)
    }
}

/// Whether a step may proceed: `check` says why not, which is asked about like
/// any failure - retried, skipped, or aborted.
fn may(path: &Path, report: &mut dyn Progress, check: impl Fn() -> Result<(), Error>) -> Result<bool, Error> {
    loop {
        let Err(error) = check() else {
            return Ok(true);
        };
        match report.failed(path, &error) {
            Reply::Retry => {}
            Reply::Skip | Reply::Delete => return Ok(false),
            Reply::Abort => return Err(error),
        }
    }
}

/// Why `to` cannot move back to `from`, if not: it is gone, it changed, or
/// something took its old place.
fn check_moved(from: &Path, to: &Path, mark: &Mark, leaving: &HashSet<&Path>) -> Result<(), Error> {
    // Only moved back, it may have been changed since - a file saved in a moved
    // directory - and loses nothing by going home. It must be the same entry,
    // though, not another under its name.
    match Mark::of(to, false) {
        None => return Err(Error::new(std::io::ErrorKind::NotFound, t!("\"{name}\" is no longer there", name = to.display()))),
        Some(now) if !mark.same_entry(&now) => return Err(Error::other(t!("\"{name}\" has changed since", name = to.display()))),
        Some(_) => {}
    }
    // A name another of the same renames is leaving is free once it has.
    if path_exists(from) && !crate::fs_ops::is_same_entry(from, to) && !leaving.contains(from) {
        return Err(Error::new(std::io::ErrorKind::AlreadyExists, t!("{path} already exists", path = from.display())));
    }
    Ok(())
}

/// Why `path` is not as the job left it, if not.
fn check_left(path: &Path, mark: &Mark, deep: bool) -> Result<(), Error> {
    match Mark::of(path, deep) {
        None => Err(Error::new(std::io::ErrorKind::NotFound, t!("\"{name}\" is no longer there", name = path.display()))),
        Some(now) if now != *mark => Err(Error::other(t!("\"{name}\" has changed since", name = path.display()))),
        Some(_) => Ok(()),
    }
}

/// The worker behind Ctrl+Z: the journal replayed backwards, one step at a
/// time, each counted once.
fn run_undo(undo: Undo, mut progress: JobProgress<'_>) {
    let _ = progress.updates.send(JobUpdate::Total(undo.steps.len() as u64));
    let outcome = match undo.kind {
        UndoKind::Rename => undo_renames(&undo.steps, &mut progress),
        UndoKind::Edit => undo_edit(undo.steps, &mut progress),
        _ => undo_each(undo.steps, &mut progress),
    };
    progress.finish(outcome);
}

/// Names restored together, through scratch names for chains - each refused
/// individually if changed.
fn undo_renames(steps: &[Done], report: &mut dyn Progress) -> Result<Transfer, Error> {
    let leaving: HashSet<&Path> = steps
        .iter()
        .filter_map(|step| match step {
            Done::Moved { to, .. } => Some(to.as_path()),
            _ => None,
        })
        .collect();
    let mut back = Vec::new();
    for step in steps {
        let Done::Moved { from, to, mark } = step else { continue };
        if !report.step(Step::Starting(to)) {
            return Ok(Transfer::Cancelled);
        }
        if may(to, report, || check_moved(from, to, mark, &leaving))? {
            back.push((to.clone(), from.clone()));
        }
    }
    rename_all(&back).map_err(|(_, error)| error)?;
    remove_made_dirs(steps);
    Ok(if report.step(Step::Advanced(steps.len() as u64)) { Transfer::Done } else { Transfer::Cancelled })
}

/// Remove the folders `steps` made, innermost first, each only if nothing is
/// in it - something put there since stays, and its folder with it.
fn remove_made_dirs(steps: &[Done]) {
    for step in steps.iter().rev() {
        if let Done::MadeDir { path } = step {
            let _ = std::fs::remove_dir(path);
        }
    }
}

/// Undo Ctrl+E's job in reverse: delete the copies, restore the renames
/// together, and restore what was trashed.
fn undo_edit(steps: Vec<Done>, report: &mut dyn Progress) -> Result<Transfer, Error> {
    let (copies, rest): (Vec<Done>, Vec<Done>) = steps.into_iter().partition(|step| matches!(step, Done::Copied { .. }));
    let (renames, trashed): (Vec<Done>, Vec<Done>) = rest.into_iter().partition(|step| matches!(step, Done::Moved { .. }));
    for outcome in [undo_each(copies, report)?, undo_renames(&renames, report)?, undo_each(trashed, report)?] {
        if outcome == Transfer::Cancelled {
            return Ok(Transfer::Cancelled);
        }
    }
    Ok(Transfer::Done)
}

/// Undo each step, last first.
fn undo_each(steps: Vec<Done>, report: &mut dyn Progress) -> Result<Transfer, Error> {
    for step in steps.into_iter().rev() {
        let outcome = match step {
            Done::Moved { from, to, mark } => {
                if !report.step(Step::Starting(&to)) {
                    return Ok(Transfer::Cancelled);
                }
                if may(&to, report, || check_moved(&from, &to, &mark, &HashSet::new()))? {
                    move_path(to, from, &mut InSteps(report))?
                } else {
                    Transfer::Done
                }
            }
            Done::Copied { to, mark } => {
                if !report.step(Step::Starting(&to)) {
                    return Ok(Transfer::Cancelled);
                }
                if may(&to, report, || check_left(&to, &mark, true))? {
                    delete_path(to, mark.is_dir(), &mut InSteps(report))?
                } else {
                    Transfer::Done
                }
            }
            Done::MadeDir { path } => {
                let _ = std::fs::remove_dir(path);
                Transfer::Done
            }
            Done::Trashed { from, since } => {
                if !report.step(Step::Starting(&from)) {
                    return Ok(Transfer::Cancelled);
                }
                may(&from, report, || restore(&from, since))?;
                Transfer::Done
            }
        };
        if outcome == Transfer::Cancelled || !report.step(Step::Advanced(1)) {
            return Ok(Transfer::Cancelled);
        }
    }
    Ok(Transfer::Done)
}

/// Restore what was trashed from `from` no earlier than `since` - the latest,
/// if trashed more than once - unless something took its place.
#[cfg(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
fn restore(from: &Path, since: i64) -> Result<(), Error> {
    if path_exists(from) {
        return Err(Error::new(std::io::ErrorKind::AlreadyExists, t!("{path} already exists", path = from.display())));
    }
    // The trash records the system's spelling of the origin, which a path
    // through a link is not.
    let resolved = from.parent().and_then(|parent| parent.canonicalize().ok()).zip(from.file_name()).map(|(parent, name)| parent.join(name));
    let items = trash::os_limited::list().map_err(|error| Error::other(error.to_string()))?;
    // A second either way: the trash keeps whole seconds, in local time.
    let item = items
        .into_iter()
        .filter(|item| item.time_deleted >= since - 1)
        .filter(|item| {
            let original = item.original_path();
            original == from || Some(&original) == resolved.as_ref()
        })
        .max_by_key(|item| item.time_deleted)
        .ok_or_else(|| Error::new(std::io::ErrorKind::NotFound, t!("\"{name}\" is not in the trash", name = from.display())))?;
    trash::os_limited::restore_all([item]).map_err(|error| match error {
        trash::Error::RestoreCollision { path, .. } => Error::new(std::io::ErrorKind::AlreadyExists, t!("{path} already exists", path = path.display())),
        other => Error::other(format!("{other:?}")),
    })
}

/// On macOS the trash can be written but not browsed.
#[cfg(not(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")))))]
fn restore(_from: &Path, _since: i64) -> Result<(), Error> {
    Err(Error::new(std::io::ErrorKind::Unsupported, t!("Restoring from the trash is not supported on macOS")))
}
