//! A directory listing's parts: each entry's row, its attributes and owner, and
//! the git branch and user@host shown above.

use super::*;

/// Permission bits as `ls -l` writes them. The mode comes from metadata the
/// listing already has, so this costs no syscall.
#[cfg(unix)]
fn format_attributes(metadata: &fs::Metadata, is_dir: bool, is_symlink: bool) -> String {
    use std::os::unix::fs::PermissionsExt;

    let kind = if is_symlink {
        'l'
    } else if is_dir {
        'd'
    } else {
        '-'
    };
    let mut text = String::with_capacity(10);
    text.push(kind);
    text.push_str(&mode_string(metadata.permissions().mode()));
    text
}

/// The nine permission bits as `ls -l` writes them, `rwxr-xr-x`. Each triplet's
/// execute slot also shows setuid/setgid/sticky, which would otherwise be
/// invisible. On every system: archives store them too.
pub fn mode_string(mode: u32) -> String {
    let triplet = |shift: u32, special: u32, on: char| {
        let bits = mode >> shift;
        let execute = bits & 0o1 != 0;
        [
            if bits & 0o4 != 0 { 'r' } else { '-' },
            if bits & 0o2 != 0 { 'w' } else { '-' },
            match (mode & special != 0, execute) {
                (true, true) => on,
                (true, false) => on.to_ascii_uppercase(),
                (false, true) => 'x',
                (false, false) => '-',
            },
        ]
    };

    let mut text = String::with_capacity(9);
    text.extend(triplet(6, 0o4000, 's'));
    text.extend(triplet(3, 0o2000, 's'));
    text.extend(triplet(0, 0o1000, 't'));
    text
}

#[cfg(windows)]
fn format_attributes(metadata: &fs::Metadata, _is_dir: bool, is_symlink: bool) -> String {
    use std::os::windows::fs::MetadataExt;

    const READONLY: u32 = 0x0000_0001;
    const HIDDEN: u32 = 0x0000_0002;
    const SYSTEM: u32 = 0x0000_0004;
    const DIRECTORY: u32 = 0x0000_0010;
    const ARCHIVE: u32 = 0x0000_0020;

    let flags = metadata.file_attributes();
    let flag = |bit: u32, on: char| if flags & bit != 0 { on } else { '-' };
    let kind = if is_symlink { 'l' } else { flag(DIRECTORY, 'd') };

    [kind, flag(ARCHIVE, 'a'), flag(READONLY, 'r'), flag(HIDDEN, 'h'), flag(SYSTEM, 's')].iter().collect()
}

#[cfg(not(any(unix, windows)))]
fn format_attributes(_metadata: &fs::Metadata, _is_dir: bool, _is_symlink: bool) -> String {
    String::new()
}

/// Hidden as the platform means it: a leading dot, or on Windows the hidden
/// attribute, which Explorer uses.
#[cfg(windows)]
pub fn is_hidden(_name: &str, metadata: Option<&fs::Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x0000_0002;
    metadata.is_some_and(|metadata| metadata.file_attributes() & HIDDEN != 0)
}

#[cfg(not(windows))]
pub fn is_hidden(name: &str, _metadata: Option<&fs::Metadata>) -> bool {
    name.starts_with('.')
}

/// The `..` row starting every listing except the root's.
fn parent_row() -> Item {
    Item {
        name_os: OsString::from(".."),
        name_full: "..".to_string(),
        name: "..".to_string(),
        extension: String::new(),
        is_dir: true,
        is_symlink: false,
        size: String::new(),
        size_bytes: 0,
        modified_at: None,
        attributes: String::new(),
    }
}

/// A row for an entry, from what is known of it.
fn row(name_os: OsString, is_dir: bool, is_symlink: bool, size_bytes: u64, modified_at: Option<std::time::SystemTime>, attributes: String) -> Item {
    let name_full = name_os.to_string_lossy().into_owned();
    // Lossy like the name above, for the same reason: a non-UTF-8 name must
    // still show as something. to_str() gave None for those, leaving the column
    // blank.
    let as_path = Path::new(&name_os);
    let name = if is_dir { name_full.clone() } else { as_path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
    let extension = if is_dir { String::new() } else { as_path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default() };
    let size_bytes = if is_dir { 0 } else { size_bytes };
    let size = if is_dir { "<DIR>".to_string() } else { format_size(size_bytes) };
    Item {
        name_os,
        name_full,
        name,
        extension,
        is_dir,
        is_symlink,
        size,
        size_bytes,
        modified_at,
        attributes,
    }
}

/// A row for a file below the listed directory, named by relative path -
/// `sub/notes.txt` - so it is shown, sorted and found by that, and every
/// operation reaches it through `path_in` like any other.
fn flat_row(name_os: OsString, is_symlink: bool, size_bytes: u64, modified_at: Option<std::time::SystemTime>, attributes: String) -> Item {
    let mut item = row(name_os, false, is_symlink, size_bytes, modified_at, attributes);
    if let Some(dir) = Path::new(&item.name_os).parent().filter(|dir| !dir.as_os_str().is_empty()) {
        item.name = format!("{}{}{}", dir.to_string_lossy(), std::path::MAIN_SEPARATOR, item.name);
    }
    item
}

/// Ctrl+B: every file under `path`, at any depth, in one list - `..` first, the
/// rest sorted per F11, so sorting by size shows what takes the space.
/// Directories are walked, not listed, and links to them not followed; hidden
/// entries and their contents are left out unless F11 shows them. Unreadable
/// directories are skipped, and kernel pseudo-filesystems never entered.
///
/// At most FLAT_MAX files, the second value saying whether there were more.
/// `cancel`, set once nobody wants the listing, stops the walk.
pub fn load_flat_rows(path: &Path, options: &Options, cancel: &AtomicBool) -> Result<(Vec<Item>, bool), Error> {
    let mut children = Vec::new();
    if path.parent().is_some() {
        children.push(parent_row());
    }
    let mut truncated = false;
    let mut stack: Vec<(PathBuf, PathBuf, Option<u64>)> = vec![(path.to_path_buf(), PathBuf::new(), None)];
    let mut top = true;
    'walk: while let Some((dir, relative, parent_device)) = stack.pop() {
        let device = device_of(&dir);
        if !top && device != parent_device && is_pseudo_filesystem(&dir) {
            continue;
        }
        // Only the directory itself must be readable.
        let entries = match read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if top => return Err(e),
            Err(_) => continue,
        };
        top = false;
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::new(ErrorKind::Interrupted, "stopped"));
            }
            let Ok(entry) = entry else { continue };
            let Ok(file_type) = entry.file_type() else { continue };
            let name = entry.file_name();
            let is_symlink = file_type.is_symlink();
            let metadata = if is_symlink { fs::metadata(entry.path()).or_else(|_| entry.metadata()).ok() } else { entry.metadata().ok() };
            if !options.show_hidden && is_hidden(&name.to_string_lossy(), metadata.as_ref()) {
                continue;
            }
            if file_type.is_dir() {
                stack.push((entry.path(), relative.join(&name), device));
                continue;
            }
            // A link to a directory is neither listed nor entered.
            if metadata.as_ref().is_some_and(|metadata| metadata.is_dir()) {
                continue;
            }
            if children.len() >= crate::constants::FLAT_MAX + usize::from(path.parent().is_some()) {
                truncated = true;
                break 'walk;
            }
            let size_bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_at = metadata.as_ref().and_then(|m| m.modified().ok());
            let attributes = metadata.as_ref().map(|metadata| format_attributes(metadata, false, is_symlink)).unwrap_or_default();
            children.push(flat_row(relative.join(&name).into_os_string(), is_symlink, size_bytes, modified_at, attributes));
        }
    }
    let sort_start = usize::from(path.parent().is_some());
    sort_rows(&mut children[sort_start..], options);
    Ok((children, truncated))
}

/// Find files' results for a panel: each entry at its path from `dir`, reread,
/// so one deleted or moved since drops out and a changed size shows current.
/// Sorted per F11, `..` first.
pub fn load_feed_rows(dir: &Path, feed: &[(PathBuf, bool)], options: &Options) -> Vec<Item> {
    let mut children = Vec::new();
    if dir.parent().is_some() {
        children.push(parent_row());
    }
    for (relative, _) in feed.iter().take(crate::constants::FLAT_MAX) {
        let path = dir.join(relative);
        let Ok(own) = fs::symlink_metadata(&path) else { continue };
        let is_symlink = own.file_type().is_symlink();
        let metadata = if is_symlink { fs::metadata(&path).unwrap_or(own) } else { own };
        // A link to a directory stays as Find files found it: its own entry.
        let is_dir = metadata.is_dir() && !is_symlink;
        let attributes = format_attributes(&metadata, is_dir, is_symlink);
        let mut item = row(relative.clone().into_os_string(), is_dir, is_symlink, metadata.len(), metadata.modified().ok(), attributes);
        if !is_dir && let Some(parent) = relative.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            item.name = format!("{}{}{}", parent.to_string_lossy(), std::path::MAIN_SEPARATOR, item.name);
        }
        children.push(item);
    }
    let sort_start = usize::from(dir.parent().is_some());
    sort_rows(&mut children[sort_start..], options);
    children
}

/// Ctrl+B inside an archive: every file under `inner`, from the index.
pub fn archive_flat_rows(index: &crate::archive::Index, inner: &Path, options: &Options) -> Vec<Item> {
    use crate::archive::EntryKind;
    let hidden = |path: &Path| path.components().any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."));
    let mut children = vec![parent_row()];
    for at in index.subtree(inner) {
        let entry = index.entry(at);
        let Ok(relative) = entry.path.strip_prefix(inner) else { continue };
        if entry.kind == EntryKind::Dir || relative.as_os_str().is_empty() || (!options.show_hidden && hidden(relative)) {
            continue;
        }
        let kind = if entry.kind == EntryKind::Link { 'l' } else { '-' };
        let attributes = entry.mode.map(|mode| format!("{kind}{}", mode_string(mode))).unwrap_or_default();
        children.push(flat_row(relative.as_os_str().to_os_string(), entry.kind == EntryKind::Link, entry.size, entry.modified, attributes));
    }
    sort_rows(&mut children[1..], options);
    children
}

/// The rows for the archive directory at `inner`, as a disk directory lists:
/// `..` first, which from the archive's root leads out, the rest sorted per
/// F11. Dotfiles are hidden as usual.
pub fn archive_rows(index: &crate::archive::Index, inner: &Path, options: &Options) -> Vec<Item> {
    use crate::archive::EntryKind;
    let mut children = vec![parent_row()];
    for entry in index.children(inner) {
        let name_os = entry.name().to_os_string();
        if !options.show_hidden && name_os.as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let is_dir = entry.kind == EntryKind::Dir;
        let is_symlink = entry.kind == EntryKind::Link;
        let kind = match entry.kind {
            EntryKind::Dir => 'd',
            EntryKind::Link => 'l',
            _ => '-',
        };
        let attributes = entry.mode.map(|mode| format!("{kind}{}", mode_string(mode))).unwrap_or_default();
        children.push(row(name_os, is_dir, is_symlink, entry.size, entry.modified, attributes));
    }
    sort_rows(&mut children[1..], options);
    children
}

pub fn load_directory_rows(path: &Path, options: &Options) -> Result<Vec<Item>, Error> {
    let entries: Vec<_> = read_dir(path)?.filter_map(|entry| entry.ok()).collect();

    let has_parent = path.parent().is_some();
    let mut children = Vec::with_capacity(entries.len() + usize::from(has_parent));

    // No ".." at the root.
    if has_parent {
        children.push(parent_row());
    }

    // One metadata() call (one stat) per entry, two for a symlink.
    for entry in &entries {
        let entry_path = entry.path();
        // file_type() comes from readdir's d_type - no syscall on Linux.
        let is_symlink = entry.file_type().map(|file_type| file_type.is_symlink()).unwrap_or(false);
        // DirEntry::metadata() describes the link itself, which would list a
        // link to a directory as a file: sorted among files, sized in bytes and
        // impossible to enter. Follow it, falling back to the link when the
        // target is missing, so a broken link still lists as an ordinary entry.
        let metadata = if is_symlink { fs::metadata(&entry_path).or_else(|_| entry.metadata()).ok() } else { entry.metadata().ok() };
        let is_dir = metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let name_os = entry.file_name();
        if !options.show_hidden && is_hidden(&name_os.to_string_lossy(), metadata.as_ref()) {
            continue;
        }
        let size_bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        // Formatted when drawn, in F11's format - a relative date must be, or
        // it would go stale between reloads.
        let modified_at = metadata.as_ref().and_then(|m| m.modified().ok());
        let attributes = metadata.as_ref().map(|metadata| format_attributes(metadata, is_dir, is_symlink)).unwrap_or_default();
        children.push(row(name_os, is_dir, is_symlink, size_bytes, modified_at, attributes));
    }

    // Sort on precomputed fields (no stat calls during the sort).
    let sort_start = usize::from(has_parent);
    sort_rows(&mut children[sort_start..], options);

    Ok(children)
}

/// The directories in `path` (links to them included) by name, hidden ones per
/// F11, for the tree. Nothing beyond readdir's answer is checked, except links,
/// which are followed to see what they are.
pub fn list_subdirs(path: &Path, options: &Options) -> Result<Vec<OsString>, Error> {
    let mut dirs: Vec<OsString> = Vec::new();
    for entry in read_dir(path)?.flatten() {
        let Ok(file_type) = entry.file_type() else { continue };
        let metadata = if file_type.is_symlink() { fs::metadata(entry.path()).ok() } else { None };
        let is_dir = if file_type.is_symlink() { metadata.as_ref().is_some_and(fs::Metadata::is_dir) } else { file_type.is_dir() };
        if !is_dir {
            continue;
        }
        let name = entry.file_name();
        // The hidden attribute is in the metadata on Windows; elsewhere the
        // name decides.
        let metadata = if cfg!(windows) { metadata.or_else(|| entry.metadata().ok()) } else { metadata };
        if !options.show_hidden && is_hidden(&name.to_string_lossy(), metadata.as_ref()) {
            continue;
        }
        dirs.push(name);
    }
    sort_dir_names(&mut dirs, options);
    Ok(dirs)
}

/// Directory names in the tree's order: by name, case-sensitive or not per F11,
/// and names differing only in case ordered by their bytes.
pub fn sort_dir_names(names: &mut [OsString], options: &Options) {
    names.sort_by_cached_key(|name| {
        let text = name.to_string_lossy().into_owned();
        (if options.case_sensitive { text } else { text.to_lowercase() }, name.clone())
    });
}

/// Sort `rows` per F11: directories first whatever the order, unless F11
/// mixes them, then the chosen key, with the name breaking ties so equal sizes
/// or dates list stably.
///
/// Ignoring case, each name and extension is lowered once beforehand, not at
/// every comparison - which made two new strings each time, the most of a long
/// listing's sort.
fn sort_rows(rows: &mut [Item], options: &Options) {
    if options.case_sensitive {
        rows.sort_by(|a, b| compare_rows(a, (&a.name_full, &a.extension), b, (&b.name_full, &b.extension), options));
        return;
    }
    let lowered: Vec<(String, String)> = rows.iter().map(|row| (row.name_full.to_lowercase(), row.extension.to_lowercase())).collect();
    let key = |index: usize| (lowered[index].0.as_str(), lowered[index].1.as_str());
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| compare_rows(&rows[a], key(a), &rows[b], key(b), options));
    // Each row to its place, following the cycles of the order.
    for start in 0..order.len() {
        let mut at = start;
        while order[at] != usize::MAX {
            let from = order[at];
            order[at] = usize::MAX;
            if from == start {
                break;
            }
            rows.swap(at, from);
            at = from;
        }
    }
}

/// How `a` and `b` order, with `texts` the name and extension each is
/// compared by - as they are, or lowered.
fn compare_rows(a: &Item, a_texts: (&str, &str), b: &Item, b_texts: (&str, &str), options: &Options) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    if options.dirs_first {
        match (a.is_dir, b.is_dir) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
    }

    // Names differing only in case are ordered by their bytes, as Find does -
    // not left in readdir's order, which can change between reads.
    let name = || a_texts.0.cmp(b_texts.0).then_with(|| a.name_os.cmp(&b.name_os));
    let order = match options.sort_key {
        SortKey::Name => name(),
        SortKey::Extension => a_texts.1.cmp(b_texts.1).then_with(name),
        SortKey::Size => a.size_bytes.cmp(&b.size_bytes).then_with(name),
        SortKey::Modified => a.modified_at.cmp(&b.modified_at).then_with(name),
        // Not known yet: the commands run once the panel has the listing, which
        // is resorted as their answers arrive.
        SortKey::Info => name(),
    };
    if options.sort_descending { order.reverse() } else { order }
}

/// The branch checked out in `dir`'s repository, or the commit's start when
/// detached. Read from files, as a prompt does, without running git: up from
/// `dir` to the first `.git`, a directory or, in a worktree or submodule, a
/// file naming one. None outside a repository.
pub fn git_branch(dir: &Path) -> Option<String> {
    for ancestor in dir.ancestors() {
        let dot_git = ancestor.join(".git");
        let Ok(metadata) = fs::metadata(&dot_git) else {
            continue;
        };
        let git_dir = if metadata.is_dir() {
            dot_git
        } else {
            let text = fs::read_to_string(&dot_git).ok()?;
            ancestor.join(text.trim().strip_prefix("gitdir:")?.trim())
        };
        let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
        let head = head.trim();
        return Some(match head.strip_prefix("ref:") {
            Some(reference) => {
                let reference = reference.trim();
                reference.strip_prefix("refs/heads/").unwrap_or(reference).to_string()
            }
            None => head.chars().take(7).collect(),
        });
    }
    None
}

/// The user and machine fm84 runs as, `colt@laserbeak`, and whether that is
/// root - worth knowing before a delete.
#[cfg(unix)]
pub fn user_at_host() -> (String, bool) {
    // SAFETY: geteuid cannot fail, and gethostname writes at most the given
    // length into our buffer, NUL-terminated when it fits.
    let uid = unsafe { libc::geteuid() };
    let mut buffer = [0 as libc::c_char; 256];
    let host = if unsafe { libc::gethostname(buffer.as_mut_ptr(), buffer.len() - 1) } == 0 {
        // SAFETY: the last byte was never written, so the string ends there.
        unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().into_owned()
    } else {
        String::new()
    };
    // A trailing domain tells a glance nothing.
    let host = host.split('.').next().unwrap_or_default().to_string();
    (format!("{}@{}", user_name(uid), host), uid == 0)
}

#[cfg(not(unix))]
pub fn user_at_host() -> (String, bool) {
    let variable = |name: &str| std::env::var(name).unwrap_or_default();
    (format!("{}@{}", variable("USERNAME"), variable("COMPUTERNAME")), false)
}

/// Bytes a copy of `path` writes. To a copy every hard link is a separate file,
/// so each is counted, unlike walk_dir_size's figure.
pub fn calculate_dir_size(path: &Path) -> Result<u64, Error> {
    SizeWalk {
        cancel: &AtomicBool::new(false),
        found: &mut |_| {},
        #[cfg(unix)]
        linked: None,
    }
    .dir(path, None)
    .map(Option::unwrap_or_default)
}

/// An archive entry, as the archive stores it. A directory's size is its
/// contents', which the index knows without a walk.
fn describe_in_archive(path: &Path) -> Option<Description> {
    use crate::archive::EntryKind;
    let (index, at) = crate::archive::entry_at(path)?;
    let entry = index.entry(at);
    let kind = match entry.kind {
        EntryKind::Dir => 'd',
        EntryKind::Link => 'l',
        _ => '-',
    };
    Some(Description {
        size_bytes: Some(if entry.kind == EntryKind::Dir { index.size_of(&entry.path) } else { entry.size }),
        modified: entry.modified,
        owner: entry.owner.clone().unwrap_or_default(),
        // The one thing blocking extraction, shown where it is looked at.
        attributes: [entry.mode.map(|mode| format!("{kind}{}", mode_string(mode))), entry.encrypted.then(|| t!("encrypted").to_string())]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        link: entry.link.as_ref().map(|target| target.display().to_string()),
        origin: None,
    })
}

/// Bytes in the files under `path`, links not followed. `found` hears each
/// file's size as reached, so a long walk can show progress, and `cancel` stops
/// it between entries, giving None.
///
/// Only `path` itself must be readable. Anything unreadable inside - a
/// directory locked to its owner, a file gone mid-walk - counts as nothing, as
/// du carries on past what it cannot read.
///
/// Also like du: a multiply hard-linked file counts once, and kernel
/// pseudo-filesystems are skipped - /proc alone claims a file the size of all
/// memory, and /sys thousands of pages - so sizing / gives the disk's real
/// usage.
pub fn walk_dir_size(path: &Path, cancel: &AtomicBool, found: &mut dyn FnMut(u64)) -> Result<Option<u64>, Error> {
    // A directory inside an archive, whose index already knows the size.
    if path.symlink_metadata().is_err()
        && let Some((index, at)) = crate::archive::entry_at(path)
    {
        let size = index.size_of(&index.entry(at).path);
        found(size);
        return Ok(Some(size));
    }
    SizeWalk {
        cancel,
        found,
        #[cfg(unix)]
        linked: Some(std::collections::HashSet::new()),
    }
    .dir(path, None)
}

struct SizeWalk<'a> {
    cancel: &'a AtomicBool,
    found: &'a mut dyn FnMut(u64),
    /// Hard-linked files met so far, by device and inode, when each counts
    /// once. None counts every link. Windows has no inode, and counts every
    /// one.
    #[cfg(unix)]
    linked: Option<std::collections::HashSet<(u64, u64)>>,
}

impl SizeWalk<'_> {
    /// `parent_device` is the device of `path`'s parent, None at the top. Only
    /// when the walk steps onto another device is the filesystem there checked,
    /// so walking within one costs nothing extra.
    fn dir(&mut self, path: &Path, parent_device: Option<u64>) -> Result<Option<u64>, Error> {
        let device = device_of(path);
        if (parent_device.is_none() || device != parent_device) && is_pseudo_filesystem(path) {
            return Ok(Some(0));
        }
        let mut total = 0u64;
        for entry in read_dir(path)? {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let Ok(entry) = entry else { continue };
            // file_type() uses readdir's d_type on Linux - no extra stat.
            let Ok(file_type) = entry.file_type() else { continue };
            if file_type.is_dir() {
                match self.dir(&entry.path(), device) {
                    Ok(Some(size)) => total += size,
                    Ok(None) => return Ok(None),
                    Err(_) => {}
                }
            } else if let Ok(metadata) = entry.metadata()
                && self.first_sight(&metadata)
            {
                total += metadata.len();
                (self.found)(metadata.len());
            }
        }
        Ok(Some(total))
    }

    /// False for a file already counted under another name.
    #[cfg(unix)]
    fn first_sight(&mut self, metadata: &fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        match &mut self.linked {
            Some(linked) if metadata.nlink() > 1 => linked.insert((metadata.dev(), metadata.ino())),
            _ => true,
        }
    }

    #[cfg(not(unix))]
    fn first_sight(&mut self, _metadata: &fs::Metadata) -> bool {
        true
    }
}

#[cfg(unix)]
fn device_of(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    path.symlink_metadata().ok().map(|metadata| metadata.dev())
}

#[cfg(not(unix))]
fn device_of(_path: &Path) -> Option<u64> {
    None
}

/// True for a kernel pseudo-filesystem generated on read - procfs, sysfs and
/// kin - whose sizes are not bytes on any disk.
#[cfg(target_os = "linux")]
fn is_pseudo_filesystem(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    const PSEUDO: [u32; 15] = [
        0x9fa0,      // proc
        0x6265_6572, // sysfs
        0x6462_6720, // debugfs
        0x7472_6163, // tracefs
        0x7363_6673, // securityfs
        0x0027_e0eb, // cgroup
        0x6367_7270, // cgroup2
        0xcafe_4a11, // bpf
        0x6165_676c, // pstore
        0xde5e_81e4, // efivarfs
        0x6265_6570, // configfs
        0x1cd1,      // devpts
        0x6573_5543, // fusectl
        0x4249_4e4d, // binfmt_misc
        0x1980_0202, // mqueue
    ];
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: c_path is a valid NUL-terminated string, and stats is read only
    // after statfs succeeds.
    let kind = unsafe {
        let mut stats = std::mem::zeroed::<libc::statfs>();
        if libc::statfs(c_path.as_ptr(), &mut stats) != 0 {
            return false;
        }
        // The field's width varies by architecture; every magic number fits in
        // 32 bits.
        stats.f_type as u32
    };
    PSEUDO.contains(&kind)
}

#[cfg(not(target_os = "linux"))]
fn is_pseudo_filesystem(_path: &Path) -> bool {
    false
}

/// What the columns have no room for: the exact size, the timestamp's seconds,
/// the owner, and a link's target.
pub struct Description {
    pub size_bytes: Option<u64>,
    pub modified: Option<std::time::SystemTime>,
    pub owner: String,
    pub attributes: String,
    /// A symlink's target - shown nowhere else, and the one thing worth knowing
    /// about a link.
    pub link: Option<String>,
    /// The address a download came from, as the browser kept it on the file.
    pub origin: Option<String>,
}

/// Look up one entry. Costs a stat, a readlink for links, and the owner's name -
/// so it runs when the cursor moves, not while drawing, and on its own
/// thread, where a dead mount blocks nothing. With `origin`, where a download
/// came from too, which may read a browser's history.
pub fn describe(path: &Path, is_dir: bool, origin: bool) -> Option<Description> {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return describe_in_archive(path);
    };
    let is_symlink = metadata.file_type().is_symlink();
    // A link's own size is its target path's length, which says nothing; follow
    // it for the figure. A broken one has no figure, and showing 31 bytes would
    // be worse than nothing.
    let followed = if is_symlink { fs::metadata(path).ok() } else { None };
    let size_bytes = if is_symlink { followed.as_ref().map(|target| target.len()) } else { (!is_dir).then_some(metadata.len()) };

    Some(Description {
        size_bytes,
        modified: metadata.modified().ok(),
        owner: owner_of(&metadata),
        // The link's own bits, as ls -l writes them, not the target's.
        attributes: format_attributes(&metadata, is_dir, is_symlink),
        link: is_symlink.then(|| fs::read_link(path).ok()).flatten().map(|target| target.display().to_string()),
        origin: (origin && !is_dir).then(|| download_origin(path)).flatten(),
    })
}

#[cfg(test)]
mod sort_tests {
    use super::*;

    /// Names differing only in case come in one order, whatever readdir gives -
    /// Find's order.
    #[test]
    fn names_alike_but_for_case_are_ordered_by_the_names() {
        let options = Options { case_sensitive: false, ..Options::default() };
        let names = ["readme", "README", "Readme"];
        for first in 0..names.len() {
            let mut rows: Vec<Item> = names.iter().cycle().skip(first).take(names.len()).map(|name| flat_row(OsString::from(name), false, 0, None, String::new())).collect();
            sort_rows(&mut rows, &options);
            let order: Vec<&str> = rows.iter().map(|row| row.name_full.as_str()).collect();
            assert_eq!(order, ["README", "Readme", "readme"]);
        }
        let mut dirs: Vec<OsString> = names.iter().map(OsString::from).collect();
        sort_dir_names(&mut dirs, &options);
        assert_eq!(dirs, ["README", "Readme", "readme"]);
    }

    /// Every key, either direction, either case: the same order as comparing
    /// lowered names afresh each time, as the sort once did.
    #[test]
    fn rows_sort_as_their_lowered_names_compare() {
        let names = ["b.TXT", "B.txt", "a.rs", "Zeta", "alpha.Rs", "a.rs~", "ÉCOLE.md", "école.MD", "10.txt", "9.txt"];
        let rows: Vec<Item> = names
            .iter()
            .enumerate()
            .map(|(at, name)| row(OsString::from(name), at % 3 == 0, false, (at % 4) as u64, Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs((at % 2) as u64)), String::new()))
            .collect();
        for sort_key in [SortKey::Name, SortKey::Extension, SortKey::Size, SortKey::Modified] {
            for (case_sensitive, sort_descending, dirs_first) in [(false, false, true), (false, true, false), (true, false, true), (true, true, false)] {
                let options = Options {
                    sort_key,
                    case_sensitive,
                    sort_descending,
                    dirs_first,
                    ..Options::default()
                };
                let mut sorted = rows.clone();
                sort_rows(&mut sorted, &options);
                let lower = |text: &str| if case_sensitive { text.to_string() } else { text.to_lowercase() };
                let mut expected = rows.clone();
                expected.sort_by(|a, b| compare_rows(a, (&lower(&a.name_full), &lower(&a.extension)), b, (&lower(&b.name_full), &lower(&b.extension)), &options));
                let names = |rows: &[Item]| rows.iter().map(|row| row.name_full.clone()).collect::<Vec<_>>();
                assert_eq!(names(&sorted), names(&expected), "{options:?}");
            }
        }
    }
}
