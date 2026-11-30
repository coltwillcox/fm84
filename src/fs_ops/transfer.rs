//! Copying and moving, one entry at a time, asking about clashes and failures,
//! so one bad entry does not sink the job.

use super::*;

/// A running transfer's progress reports.
pub enum Step<'a> {
    /// Starting this file. Bytes reported after belong to it.
    Starting(&'a Path),
    /// Another `amount` of the current entry is done: bytes for a copy, entries
    /// removed for a delete, each counting its total in that unit.
    Advanced(u64),
}

/// How a transfer ended. Cancelled leaves everything finished in place; only
/// the in-flight file is cleaned up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transfer {
    Done,
    Cancelled,
}

/// How one entry went, inside a walk. Skipped tells the enclosing directory
/// that something in it was left: a delete then keeps the directory, and a move
/// keeps the source directory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Outcome {
    Done,
    Skipped,
    Cancelled,
}

/// A walk with skips still finished: each skip was answered for as it came.
impl From<Outcome> for Transfer {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Cancelled => Transfer::Cancelled,
            Outcome::Done | Outcome::Skipped => Transfer::Done,
        }
    }
}

/// What to do about an entry that failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reply {
    /// Try again - after freeing space, say, or remounting a drive.
    Retry,
    /// Leave this entry and continue with the rest.
    Skip,
    /// Stop the whole job, passing the error up.
    Abort,
    /// Delete it for good instead. Offered only when trashing, for what the
    /// trash refuses; anywhere else it is a Skip.
    Delete,
}

/// Follows a running transfer.
pub trait Progress {
    /// Takes progress and says whether to continue. False stops the transfer at
    /// the next chunk or file, whichever comes first.
    fn step(&mut self, step: Step<'_>) -> bool;

    /// `path` could not be copied, moved or removed, for `error`. Asked once
    /// per failure. By default the first one ends the job.
    fn failed(&mut self, _path: &Path, _error: &Error) -> Reply {
        Reply::Abort
    }

    /// `dest` exists (a file or a link) and `source` is about to overwrite it.
    /// Asked once each; a directory onto a directory is never asked about but
    /// merged, its files asked about one at a time. By default the existing one
    /// is replaced: a caller with nobody to ask has already allowed it.
    fn exists(&mut self, _source: &Path, _dest: &Path) -> Clash {
        Clash::Replace
    }

    /// Whether each copied file is read back and its checksum compared with the
    /// original's before it takes its place.
    fn verify(&self) -> bool {
        false
    }
}

/// The answer to a taken name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clash {
    /// Overwrite it.
    Replace,
    /// Keep the existing one, and the source where it was.
    Keep,
    /// Keep the existing one, and write the source beside it under a new name:
    /// `name (2).ext`.
    KeepBoth,
    /// Stop the whole job.
    Abort,
}

/// A closure is a Progress that never answers failures, which is all a caller
/// with nobody to ask needs.
impl<F: FnMut(Step<'_>) -> bool> Progress for F {
    fn step(&mut self, step: Step<'_>) -> bool {
        self(step)
    }
}

pub type Report<'a> = &'a mut dyn Progress;

/// Run `op` for `path`, asking on failure: retry, skip this entry (None), or
/// give up with the error.
pub(super) fn attempt<T>(path: &Path, report: Report<'_>, mut op: impl FnMut(Report<'_>) -> Result<T, Error>) -> Result<Option<T>, Error> {
    loop {
        match op(&mut *report) {
            Ok(value) => return Ok(Some(value)),
            Err(error) => match report.failed(path, &error) {
                Reply::Retry => {}
                Reply::Skip | Reply::Delete => return Ok(None),
                Reply::Abort => return Err(error),
            },
        }
    }
}

/// A listing's next entry and its kind, or None when reading it failed and the
/// answer was to continue. Retry counts as Skip here: the listing has moved on,
/// and cannot be asked for the same entry.
pub(super) fn next_entry(dir: &Path, entry: Result<fs::DirEntry, Error>, report: Report<'_>) -> Result<Option<(fs::DirEntry, fs::FileType)>, Error> {
    match entry.and_then(|entry| entry.file_type().map(|file_type| (entry, file_type))) {
        Ok(pair) => Ok(Some(pair)),
        Err(error) => match report.failed(dir, &error) {
            Reply::Abort => Err(error),
            Reply::Retry | Reply::Skip | Reply::Delete => Ok(None),
        },
    }
}

/// Move by renaming, which only works within one filesystem. True if it worked;
/// otherwise the caller copies instead. Separate from move_path so callers can
/// do the instant moves before measuring the rest.
pub fn rename_in_place(source: &Path, dest: &Path) -> bool {
    rename(source, dest).is_ok()
}

/// Bytes a transfer will move, for the progress bar. Directories are walked;
/// anything unreadable counts as nothing instead of failing the job, since this
/// is only a denominator.
pub fn measure(items: &[(PathBuf, PathBuf, bool)]) -> u64 {
    items
        .iter()
        .map(|(source, _, is_dir)| {
            // A symlink is recreated, not followed, so it carries no bytes.
            if fs::symlink_metadata(source).map(|meta| meta.file_type().is_symlink()).unwrap_or(false) {
                0
            } else if *is_dir {
                calculate_dir_size(source).unwrap_or(0)
            } else {
                fs::metadata(source).map(|meta| meta.len()).unwrap_or(0)
            }
        })
        .sum()
}

/// A filesystem without room for what a job is about to write to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortfall {
    /// The target directory, standing for its filesystem.
    pub dir: PathBuf,
    pub needed: u64,
    pub free: u64,
}

/// What each of `items` will write, by destination, given `sizes` as `measure`
/// counts them. A move within one filesystem renames instead of writing, so it
/// needs no room - only a move to another one does.
pub fn writes(items: &[(PathBuf, PathBuf, bool)], sizes: &[u64], is_copy: bool) -> Vec<(PathBuf, u64)> {
    items
        .iter()
        .zip(sizes)
        .map(|((source, dest, _), &size)| {
            let renames = !is_copy && same_filesystem(source, dest);
            (dest.clone(), if renames { 0 } else { size })
        })
        .collect()
}

/// The first filesystem among `writes` (each a destination and its bytes) with
/// less room than all that goes to it, before anything is written. One that
/// will not report its space is assumed to have enough: a copy that then fails
/// is asked about like any failure.
pub fn short_of_room(writes: &[(PathBuf, u64)]) -> Option<Shortfall> {
    // Each target filesystem, keyed by a directory on it, and what goes there.
    let mut filesystems: Vec<(PathBuf, u64)> = Vec::new();
    for (dest, bytes) in writes {
        let Some(dir) = nearest_existing_dir(dest) else { continue };
        match filesystems.iter_mut().find(|(known, _)| same_filesystem(known, &dir)) {
            Some((_, needed)) => *needed = needed.saturating_add(*bytes),
            None => filesystems.push((dir, *bytes)),
        }
    }
    filesystems.into_iter().filter(|(_, needed)| *needed > 0).find_map(|(dir, needed)| {
        let free = free_space(&dir)?;
        (needed > free).then_some(Shortfall { dir, needed, free })
    })
}

/// Whether `a` and `b` share a filesystem: each as is, or, if not yet created,
/// its parent directory.
fn same_filesystem(a: &Path, b: &Path) -> bool {
    let on = |path: &Path| fs::symlink_metadata(path).ok().map(|_| path.to_path_buf()).or_else(|| nearest_existing_dir(path));
    let (Some(a), Some(b)) = (on(a), on(b)) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!((fs::symlink_metadata(&a), fs::symlink_metadata(&b)), (Ok(a), Ok(b)) if a.dev() == b.dev())
    }
    // A drive letter or a share is its own filesystem.
    #[cfg(not(unix))]
    {
        let root = |path: &Path| path.components().next().map(|component| component.as_os_str().to_ascii_lowercase());
        root(&a) == root(&b)
    }
}

/// True when copying `source` to `dest` would descend into its own output: a
/// directory copied inside itself. copy_dir_recursive creates the destination
/// before reading the source, so it then finds it, copies it, finds it again,
/// and so on until the path outgrows PATH_MAX - around a thousand levels,
/// recopying every file at each.
///
/// Paths are resolved first, so a destination reaching the source through a
/// symlink counts. A symlink source does not: it is recreated as a link, not
/// walked, so it cannot recurse.
pub fn copies_into_itself(source: &Path, dest: &Path) -> bool {
    if fs::symlink_metadata(source).map(|meta| meta.file_type().is_symlink()).unwrap_or(false) || !source.is_dir() {
        return false;
    }

    let resolve = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let source = resolve(source);
    // The destination does not exist yet, so its parent is resolved.
    let dest = match (dest.parent(), dest.file_name()) {
        (Some(parent), Some(name)) => resolve(parent).join(name),
        _ => resolve(dest),
    };
    // By component, so "/x/subfoo" is not inside "/x/sub".
    dest.starts_with(&source)
}

pub fn copy_path(source: PathBuf, dest: PathBuf, is_dir: bool, report: Report<'_>) -> Result<Transfer, Error> {
    // Refused here as well as before the transfer starts, so no caller can
    // trigger the runaway however it builds its paths.
    if copies_into_itself(&source, &dest) {
        return Err(Error::new(ErrorKind::InvalidInput, t!("Cannot copy \"{path}\" into itself", path = source.display())));
    }

    // A symlink is copied as the link itself, never its target, as cp -r does.
    // is_dir cannot decide this: it comes from DirEntry::metadata(), which does
    // not follow links, so a link to a directory arrives false here and would
    // otherwise reach copy_file_content.
    let Some(metadata) = attempt(&source, report, |_| fs::symlink_metadata(&source))? else {
        return Ok(Transfer::Done);
    };
    let outcome = if metadata.file_type().is_symlink() {
        match settle_clash(&source, &dest, report) {
            Ok(target) => copy_link(&source, &target, report)?,
            Err(outcome) => outcome,
        }
    } else if is_dir {
        copy_dir_recursive(&source, &dest, report)?
    } else {
        match settle_clash(&source, &dest, report) {
            Ok(target) => copy_file(&source, &target, report)?,
            Err(outcome) => outcome,
        }
    };
    Ok(outcome.into())
}

/// Where to write `source` when `dest` may exist: at `dest` itself, or beside
/// it under a new name. A file or link in the way is asked about; a directory
/// is not - a directory merges into it, and a file onto it fails, asked about
/// as a failure. Err for how the entry ended unwritten: skipped, or the job
/// stopped.
pub(super) fn settle_clash(source: &Path, dest: &Path, report: Report<'_>) -> Result<PathBuf, Outcome> {
    match dest.symlink_metadata() {
        Ok(existing) if !existing.is_dir() => {}
        _ => return Ok(dest.to_path_buf()),
    }
    match report.exists(source, dest) {
        Clash::Replace => Ok(dest.to_path_buf()),
        Clash::KeepBoth => Ok(free_name(dest)),
        Clash::Keep => {
            // Counted as done, so the bar still reaches the end.
            let bytes = source.symlink_metadata().map_or(0, |metadata| if metadata.is_file() { metadata.len() } else { 0 });
            let carry_on = report.step(Step::Starting(source)) && report.step(Step::Advanced(bytes));
            Err(if carry_on { Outcome::Skipped } else { Outcome::Cancelled })
        }
        Clash::Abort => Err(Outcome::Cancelled),
    }
}

/// Recreate a link, asking on failure.
fn copy_link(source: &Path, dest: &Path, report: Report<'_>) -> Result<Outcome, Error> {
    let copied = attempt(source, report, |_| {
        clear_for_link(dest)?;
        copy_symlink(source, dest)
    })?;
    Ok(if copied.is_some() { Outcome::Done } else { Outcome::Skipped })
}

/// Copy a file, asking on failure. A retry starts the file over:
/// copy_file_content has removed what it wrote before failing.
fn copy_file(source: &Path, dest: &Path, report: Report<'_>) -> Result<Outcome, Error> {
    Ok(match attempt(source, report, |report| copy_file_content(source, dest, report))? {
        Some(Transfer::Done) => Outcome::Done,
        Some(Transfer::Cancelled) => Outcome::Cancelled,
        None => Outcome::Skipped,
    })
}

/// Recreate a symlink at the destination, with the original's target.
#[cfg(unix)]
fn copy_symlink(source: &Path, dest: &Path) -> Result<(), Error> {
    std::os::unix::fs::symlink(fs::read_link(source)?, dest)
}

#[cfg(windows)]
fn copy_symlink(source: &Path, dest: &Path) -> Result<(), Error> {
    let target = fs::read_link(source)?;
    // Windows picks the call by link kind, and creating one needs Developer
    // Mode or elevation - the error reaches the user either way.
    if source.is_dir() { std::os::windows::fs::symlink_dir(target, dest) } else { std::os::windows::fs::symlink_file(target, dest) }
}

/// Copy a file's content, then its times and permissions - so scripts and
/// programs stay executable, and a move across filesystems keeps the file's
/// dates. Setting them may fail: on a filesystem without Unix permissions (ext4
/// to exFAT, say) it does, with EPERM, and the copy is still good.
///
/// The copy runs in COPY_CHUNK pieces, giving a place to report progress and
/// notice a cancel. Each piece is still an io::copy, over a reader limited to
/// the chunk instead of our own buffer, which keeps the platform's fast path -
/// copy_file_range on Linux.
fn copy_file_content(source: &Path, dest: &Path, report: Report<'_>) -> Result<Transfer, Error> {
    // Links are recreated before this point, so what arrives is the entry
    // itself. A pipe or device would block the worker in open() or read
    // forever, beyond Esc's reach. cp -R recreates them instead of reading;
    // short of that, refusing is safe.
    let metadata = fs::symlink_metadata(source)?;
    if !metadata.is_file() {
        return Err(not_regular(source));
    }
    if !report.step(Step::Starting(source)) {
        return Ok(Transfer::Cancelled);
    }

    let mut src_file = File::open(source)?;
    let finish = |dst_file: &File, temp: &Path| {
        keep_times(dst_file, &metadata);
        let _ = fs::set_permissions(temp, metadata.permissions());
    };
    if !report.verify() {
        return write_beside(dest, &mut src_file, report, &finish, None);
    }
    // The source is hashed while read for the copy, so it is read once; the
    // copy is then read back and hashed separately.
    let hasher = std::cell::RefCell::new(sha2::Sha256::default());
    let mut hashing = Hashing { inner: src_file, hasher: &hasher };
    write_beside(dest, &mut hashing, report, &finish, Some(&|temp, report| read_back(temp, &hasher, report)))
}

/// A reader hashing what passes through it.
pub(super) struct Hashing<'a, R> {
    pub(super) inner: R,
    pub(super) hasher: &'a std::cell::RefCell<sha2::Sha256>,
}

impl<R: Read> Read for Hashing<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer)?;
        sha2::Digest::update(&mut *self.hasher.borrow_mut(), &buffer[..read]);
        Ok(read)
    }
}

/// Read back a copy, written whole beside its target, and check it matches
/// `source`'s hash: Done if so, an error if not. Flushed to the device and
/// dropped from the page cache first, so the read sees what the device kept,
/// not what memory still holds from writing. Counted on the bar like the copy.
pub(super) fn read_back(temp: &Path, source: &std::cell::RefCell<sha2::Sha256>, report: Report<'_>) -> Result<Transfer, Error> {
    use sha2::Digest;
    let mut file = File::open(temp)?;
    file.sync_all()?;
    forget_cached(&file);
    let mut hasher = sha2::Sha256::default();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        hasher.update(&buffer[..read]);
        if !report.step(Step::Advanced(read as u64)) {
            return Ok(Transfer::Cancelled);
        }
    }
    if hasher.finalize() != source.borrow().clone().finalize() {
        return Err(Error::other(t!("The copy reads back differently from the original")));
    }
    Ok(Transfer::Done)
}

/// Drop `file` from the page cache, so the next read goes to the device. Where
/// that is impossible the read may come from memory; the preceding flush has
/// still made the device take the bytes.
#[cfg(any(target_os = "linux", target_os = "android", target_os = "freebsd"))]
fn forget_cached(file: &File) {
    use std::os::fd::AsRawFd;
    // SAFETY: a valid descriptor, and advice the kernel may ignore.
    unsafe {
        libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
    }
}

#[cfg(target_vendor = "apple")]
fn forget_cached(file: &File) {
    use std::os::fd::AsRawFd;
    // SAFETY: a valid descriptor; reads through it then bypass the cache.
    unsafe {
        libc::fcntl(file.as_raw_fd(), libc::F_NOCACHE, 1);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "freebsd", target_vendor = "apple")))]
fn forget_cached(_file: &File) {}

/// A check of a fully written file before it takes its place: Done to allow it,
/// Cancelled or an error to discard it.
pub(super) type Check<'a> = &'a dyn Fn(&Path, Report<'_>) -> Result<Transfer, Error>;

/// Write `reader`'s content to `dest`, reporting each chunk, and `finish` the
/// file (times, mode) before it takes its place. Generic, not `dyn Read`, so
/// file-to-file copies keep the platform's fast path.
///
/// The bytes go to a temporary beside the destination, renamed into place once
/// complete. Only an overwrite, or a merge into an existing directory, finds
/// something at the destination; that file is somebody's, and writing over it
/// directly would destroy it the moment the copy began. Where nothing is there,
/// a file written under its final name would still be half a file whenever the
/// copy stopped short - fm84 quit or killed - and would pass for a whole one. A
/// leftover temporary plainly is not.
///
/// `check`, if given, inspects the finished temporary before it takes its
/// place: an error leaves nothing behind, as a failed write does.
pub(super) fn write_beside<R: Read + ?Sized>(dest: &Path, reader: &mut R, report: Report<'_>, finish: &dyn Fn(&File, &Path), check: Option<Check<'_>>) -> Result<Transfer, Error> {
    let replacing = dest.symlink_metadata().is_ok();
    let (temp, mut dst_file) = temp_beside(dest)?;
    // What a failure or cancel midway leaves: nothing of ours.
    let discard = |dst_file: File| {
        drop(dst_file);
        let _ = remove_file(&temp);
    };
    loop {
        let copied = match io::copy(&mut (&mut *reader).take(COPY_CHUNK), &mut dst_file) {
            Ok(copied) => copied,
            Err(e) => {
                // A read or write failing midway - a full disk, a lost device.
                // Whatever was at the destination is untouched.
                discard(dst_file);
                return Err(e);
            }
        };
        if copied == 0 {
            finish(&dst_file, &temp);
            drop(dst_file);
            if let Some(check) = check {
                match check(&temp, &mut *report) {
                    Ok(Transfer::Done) => {}
                    outcome => {
                        let _ = remove_file(&temp);
                        return outcome;
                    }
                }
            }
            place(&temp, dest, replacing)?;
            return Ok(Transfer::Done);
        }
        if !report.step(Step::Advanced(copied)) {
            // Half a file that will never be finished.
            discard(dst_file);
            return Ok(Transfer::Cancelled);
        }
    }
}

/// Move a complete temporary into place: the one moment the destination
/// changes, all at once - readers see the old bytes or the new. `replacing`
/// says something was there when writing began and may be overwritten. The
/// temporary goes either way.
pub(crate) fn place(temp: &Path, dest: &Path, replacing: bool) -> Result<(), Error> {
    let placed = try_place(temp, dest, replacing);
    if placed.is_err() {
        let _ = remove_file(temp);
    }
    placed
}

/// As `place`, but a temporary that could not be placed is kept, to try it
/// under another name when this one was taken meanwhile.
pub(crate) fn try_place(temp: &Path, dest: &Path, replacing: bool) -> Result<(), Error> {
    if replacing {
        // A rename replaces a link without following it, in one step. Clearing
        // it first lost the link whenever the rename then failed; that is kept
        // for where the rename refuses - Windows, over a link to a directory.
        rename(temp, dest).or_else(|_| clear_link(dest).and_then(|()| rename(temp, dest)))
    } else if path_exists(dest) {
        // Taken during the copy, and nobody allowed replacing it. A rename
        // would replace it silently.
        Err(Error::new(ErrorKind::AlreadyExists, t!("Destination already exists: {path}", path = dest.display())))
    } else {
        rename(temp, dest)
    }
}

/// Place a complete temporary at `wanted`, or - something being there, or
/// arriving meanwhile - beside it as `name (2)`, never over anything. Returns
/// where it went; the temporary is removed if it could not be placed.
pub fn place_free(temp: &Path, wanted: &Path) -> Result<PathBuf, Error> {
    let mut tries = 0;
    loop {
        let target = if path_exists(wanted) { free_name(wanted) } else { wanted.to_path_buf() };
        match try_place(temp, &target, false) {
            Ok(()) => return Ok(target),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && tries < 5 => tries += 1,
            Err(error) => {
                let _ = remove_file(temp);
                return Err(error);
            }
        }
    }
}

/// Write `bytes` whole as a new file at `wanted`, or numbered beside what is
/// there - never over it. Returns where it went.
pub fn write_new(wanted: &Path, bytes: &[u8]) -> Result<PathBuf, Error> {
    let (temp, mut file) = temp_beside(wanted)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written {
        let _ = remove_file(&temp);
        return Err(error);
    }
    place_free(&temp, wanted)
}

/// Give a copy its source's access and modified times, as cp -p and file
/// managers do. May fail, like permissions: some filesystems keep no such
/// times, or refuse ours.
pub(super) fn keep_times(dest: &File, metadata: &fs::Metadata) {
    let mut times = fs::FileTimes::new();
    if let Ok(modified) = metadata.modified() {
        times = times.set_modified(modified);
    }
    if let Ok(accessed) = metadata.accessed() {
        times = times.set_accessed(accessed);
    }
    let _ = dest.set_times(times);
}

/// keep_times for a directory, once everything is inside - each copied file
/// changes its modified time. Opening a directory to set them fails on Windows,
/// which only loses the times.
pub(super) fn keep_dir_times(dest: &Path, metadata: &fs::Metadata) {
    if let Ok(dir) = File::open(dest) {
        keep_times(&dir, metadata);
    }
}

fn copy_dir_recursive(source: &Path, dest: &Path, report: Report<'_>) -> Result<Outcome, Error> {
    if attempt(dest, report, |_| fs::create_dir_all(dest))?.is_none() {
        return Ok(Outcome::Skipped);
    }
    let Some(entries) = attempt(source, report, |_| read_dir(source))? else {
        return Ok(Outcome::Skipped);
    };

    let mut skipped = false;
    for entry in entries {
        let Some((entry, file_type)) = next_entry(source, entry, report)? else {
            skipped = true;
            continue;
        };
        let entry_path = entry.path();
        let dest_path = dest.join(entry.file_name());

        // file_type() describes the entry itself; is_dir() would follow the
        // link, copying the target's contents - and a link to an ancestor
        // recurses until the path outgrows PATH_MAX. cp -r recreates the link,
        // so do that.
        let outcome = if file_type.is_dir() {
            copy_dir_recursive(&entry_path, &dest_path, &mut *report)?
        } else {
            match settle_clash(&entry_path, &dest_path, &mut *report) {
                Err(outcome) => outcome,
                Ok(target) if file_type.is_symlink() => copy_link(&entry_path, &target, &mut *report)?,
                Ok(target) => copy_file(&entry_path, &target, &mut *report)?,
            }
        };
        match outcome {
            Outcome::Cancelled => return Ok(Outcome::Cancelled),
            Outcome::Skipped => skipped = true,
            Outcome::Done => {}
        }
    }

    // Last, once everything is inside: a read-only directory given its mode
    // first would refuse the files copied into it. May fail, as for files.
    if let Ok(metadata) = fs::metadata(source) {
        keep_dir_times(dest, &metadata);
        let _ = fs::set_permissions(dest, metadata.permissions());
    }
    Ok(if skipped { Outcome::Skipped } else { Outcome::Done })
}

/// Move `source` to `dest`. Where `dest` exists it goes through move_across: a
/// file in the way is asked about, and a directory onto a directory is merged -
/// a rename cannot replace a non-empty directory, so that goes entry by entry.
pub fn move_path(source: PathBuf, dest: PathBuf, report: Report<'_>) -> Result<Transfer, Error> {
    if path_exists(&dest) {
        return Ok(move_across(&source, &dest, report)?.into());
    }

    // Try a rename first (fast, same filesystem).
    let renamed = attempt(&source, report, |_| match rename(&source, &dest) {
        Ok(()) => Ok(true),
        Err(e) if is_cross_device(&e) => Ok(false),
        Err(e) => Err(e),
    })?;
    match renamed {
        Some(true) | None => Ok(Transfer::Done),
        Some(false) => Ok(move_across(&source, &dest, report)?.into()),
    }
}

/// Move what one rename could not: across filesystems, or into an existing
/// directory. Entry by entry, each source removed only once its copy is
/// complete - so a skip, cancel or error midway leaves every entry either moved
/// or in place, never lost from both. A directory with skipped contents stays
/// behind, holding them.
fn move_across(source: &Path, dest: &Path, report: Report<'_>) -> Result<Outcome, Error> {
    let Some(metadata) = attempt(source, report, |_| fs::symlink_metadata(source))? else {
        return Ok(Outcome::Skipped);
    };
    // Another name for the very same file - a hard link. It is already there,
    // so the move only needs to remove the old name, as mv does. A rename
    // between the two would report success and do nothing, leaving the source
    // in place and its directory refusing removal as non-empty. Nothing would
    // be overwritten, so nothing is asked.
    if !metadata.is_dir() && is_same_entry(source, dest) {
        let bytes = if metadata.is_file() { metadata.len() } else { 0 };
        if !report.step(Step::Starting(source)) || !report.step(Step::Advanced(bytes)) {
            return Ok(Outcome::Cancelled);
        }
        let removed = attempt(source, report, |_| remove_file(source))?;
        return Ok(if removed.is_some() { Outcome::Done } else { Outcome::Skipped });
    }

    // Asked first, since the rename below would replace it silently - and asked
    // where: over it, or beside it.
    let dest = if metadata.is_dir() {
        dest.to_path_buf()
    } else {
        match settle_clash(source, dest, report) {
            Ok(target) => target,
            Err(outcome) => return Ok(outcome),
        }
    };
    let dest = dest.as_path();

    // Within one filesystem - merging into an existing directory - a rename
    // does it at once: a file replaces the one in the way, and a directory
    // moves whole when nothing blocks it. Across filesystems it fails at once,
    // costing nothing to try.
    if rename(source, dest).is_ok() {
        if !metadata.is_dir() {
            let bytes = if metadata.file_type().is_symlink() { 0 } else { metadata.len() };
            if !report.step(Step::Starting(source)) || !report.step(Step::Advanced(bytes)) {
                return Ok(Outcome::Cancelled);
            }
        }
        return Ok(Outcome::Done);
    }

    if !metadata.is_dir() {
        let copied = if metadata.file_type().is_symlink() { copy_link(source, dest, report)? } else { copy_file(source, dest, report)? };
        if copied != Outcome::Done {
            return Ok(copied);
        }
        let removed = attempt(source, report, |_| remove_file(source))?;
        return Ok(if removed.is_some() { Outcome::Done } else { Outcome::Skipped });
    }

    if attempt(dest, report, |_| fs::create_dir_all(dest))?.is_none() {
        return Ok(Outcome::Skipped);
    }
    let Some(entries) = attempt(source, report, |_| read_dir(source))? else {
        return Ok(Outcome::Skipped);
    };
    let mut skipped = false;
    for entry in entries {
        let Some((entry, _)) = next_entry(source, entry, report)? else {
            skipped = true;
            continue;
        };
        match move_across(&entry.path(), &dest.join(entry.file_name()), &mut *report)? {
            Outcome::Cancelled => return Ok(Outcome::Cancelled),
            Outcome::Skipped => skipped = true,
            Outcome::Done => {}
        }
    }
    if skipped {
        return Ok(Outcome::Skipped);
    }

    keep_dir_times(dest, &metadata);
    let _ = fs::set_permissions(dest, metadata.permissions());
    let removed = attempt(source, report, |_| remove_dir(source))?;
    Ok(if removed.is_some() { Outcome::Done } else { Outcome::Skipped })
}

/// A real directory, not a link to one.
fn is_real_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|metadata| metadata.is_dir())
}

/// Each source's destination when copied or moved to `destination`, as cp and
/// mv read it. Into an existing directory, or one named with a trailing
/// separator (`names_dir`), each goes under its own name. Anything else is the
/// single source's new path - several cannot share one name - and its parent
/// directory must exist.
pub fn transfer_targets(sources: &[(PathBuf, bool)], destination: &Path, names_dir: bool) -> Result<Vec<(PathBuf, PathBuf, bool)>, String> {
    if destination.is_dir() {
        return Ok(sources.iter().map(|(source, is_dir)| (source.clone(), destination.join(source.file_name().unwrap_or_default()), *is_dir)).collect());
    }
    if names_dir {
        return Err(t!("No such directory: {path}", path = destination.display()));
    }
    let [(source, is_dir)] = sources else {
        return Err(t!("{count} items need a directory to go into, and {path} is not one", count = sources.len(), path = destination.display()));
    };
    match destination.parent() {
        Some(parent) if parent.is_dir() => Ok(vec![(source.clone(), destination.to_path_buf(), *is_dir)]),
        Some(parent) => Err(t!("No such directory: {path}", path = parent.display())),
        None => Err(t!("Cannot copy to {path}", path = destination.display())),
    }
}

/// What a copy or move would overwrite, checked for every item before any
/// starts - bailing out midway would leave some done and others not. Returns
/// the taken destinations, for the caller to ask about or refuse. What no
/// answer could make safe is an error instead: an item onto itself, which
/// overwriting would empty before reading; a directory into itself, which never
/// ends; and a file and a directory in each other's place, where replacing
/// would discard a whole tree.
pub fn check_destinations(items: &[(PathBuf, PathBuf, bool)]) -> Result<Vec<PathBuf>, String> {
    let mut taken = Vec::new();
    for (source, dest, _) in items {
        if !path_exists(dest) {
            continue;
        }
        if is_same_entry(source, dest) {
            return Err(t!("\"{path}\" is already there", path = source.display()));
        }
        match (is_real_dir(source), is_real_dir(dest)) {
            (false, true) => return Err(t!("Cannot replace directory {path} with a file", path = dest.display())),
            (true, false) => return Err(t!("Cannot replace file {path} with a directory", path = dest.display())),
            _ => {}
        }
        taken.push(dest.clone());
    }
    // A destination inside the source would be copied into itself, filling the
    // disk.
    if let Some((source, _, _)) = items.iter().find(|(source, dest, _)| copies_into_itself(source, dest)) {
        return Err(t!("Cannot copy \"{path}\" into itself", path = source.display()));
    }
    Ok(taken)
}

/// True for a rename's cross-filesystem error: EXDEV on Unix,
/// ERROR_NOT_SAME_DEVICE on Windows. Matched by kind, not number - they are 18
/// and 17, and 17 on Unix is EEXIST, which is no reason to copy.
pub(super) fn is_cross_device(error: &Error) -> bool {
    error.kind() == ErrorKind::CrossesDevices
}

#[cfg(test)]
mod tests;
