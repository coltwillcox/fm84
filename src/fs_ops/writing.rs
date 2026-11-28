//! Creating entries - files, directories, links, new names - and saving the
//! editor's file whole, beside the old one, before swapping it in.

use super::*;

pub fn rename_path(original_path: PathBuf, new_path: PathBuf) -> Result<(), Error> {
    rename(original_path, new_path)?;
    Ok(())
}

/// Create an empty file, refusing if anything exists - create_new fails instead
/// of truncating, as create_dir refuses.
pub fn create_file(path: PathBuf) -> Result<(), Error> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    Ok(())
}

pub fn create_directory(path: PathBuf) -> Result<(), Error> {
    create_dir(path)?;
    Ok(())
}

/// A symbolic link at `link` to `target`, as `ln -s` makes. Never over anything
/// existing, dangling links included. Windows uses a different kind for
/// directories, and refuses both without Developer Mode or the privilege.
pub fn create_symlink(target: &Path, link: &Path, is_dir: bool) -> Result<(), Error> {
    if path_exists(link) {
        return Err(Error::new(ErrorKind::AlreadyExists, t!("{path} already exists", path = link.display())));
    }
    #[cfg(unix)]
    {
        let _ = is_dir;
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        if is_dir { std::os::windows::fs::symlink_dir(target, link) } else { std::os::windows::fs::symlink_file(target, link) }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, is_dir);
        Err(Error::new(ErrorKind::Unsupported, t!("Symbolic links are not supported here")))
    }
}

/// A hard link at `link` to the file `target`, as `ln` makes: another name for
/// the same file, on the same filesystem. Never over anything existing, and
/// never to a directory, which no supported filesystem allows.
pub fn create_hard_link(target: &Path, link: &Path, is_dir: bool) -> Result<(), Error> {
    if is_dir {
        return Err(Error::new(ErrorKind::InvalidInput, t!("a directory cannot be hard linked")));
    }
    if path_exists(link) {
        return Err(Error::new(ErrorKind::AlreadyExists, t!("{path} already exists", path = link.display())));
    }
    // For a symbolic link, its target. Linux would link the symlink itself,
    // macOS its target; and a second name for a relative symlink, in another
    // directory, would point at nothing.
    let target = if target.is_symlink() { std::fs::canonicalize(target)? } else { target.to_path_buf() };
    std::fs::hard_link(target, link)
}

/// Save `content` to `path` so a failure partway - full disk, lost device, fm84
/// killed - leaves the old file instead of a truncated one. Writing in place
/// empties the file the moment the write starts; instead the bytes go to a
/// temporary beside it, flushed and then renamed into place, so the file is
/// whole either way.
///
/// A rename puts a new file in the old one's place, which is not always the
/// same as changing it. Where the difference would show, the file is written in
/// place as before:
/// - it has other hard links, which would keep the old content;
/// - its owner cannot be kept, as when editing someone else's group-writable
///   file;
/// - its directory cannot be written, though the file can.
pub fn save_file(path: &Path, content: &[u8]) -> Result<(), Error> {
    // Through a link to its target: renaming over the link would replace it
    // with a regular file and leave the target unedited.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let in_place = || fs::write(&target, content);

    let Ok(metadata) = fs::metadata(&target) else {
        // Deleted since it was opened, so nothing to protect.
        return in_place();
    };
    if !metadata.is_file() {
        return Err(not_regular(&target));
    }
    // Checked on the file itself, since a rename needs only the directory: a
    // read-only file would otherwise be silently replaced. Opened without
    // truncating, so checking changes nothing.
    File::options().write(true).open(&target)?;
    if has_other_links(&metadata) {
        return in_place();
    }

    let (temp, mut file) = match temp_beside(&target) {
        Ok(pair) => pair,
        Err(e) if e.kind() == ErrorKind::PermissionDenied => return in_place(),
        Err(e) => return Err(e),
    };
    if keep_owner(&file, &metadata).is_err() {
        drop(file);
        let _ = remove_file(&temp);
        return in_place();
    }
    // After the owner, which can clear setuid and setgid.
    let written = file.write_all(content).and_then(|()| file.set_permissions(metadata.permissions())).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written.and_then(|()| rename(&temp, &target)) {
        let _ = remove_file(&temp);
        return Err(e);
    }
    Ok(())
}

#[cfg(unix)]
fn has_other_links(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.nlink() > 1
}

#[cfg(not(unix))]
fn has_other_links(_metadata: &fs::Metadata) -> bool {
    false
}

/// Give the temporary the owner and group of the file it replaces. Only root
/// can give a file away, but anyone can set what is already theirs, so this
/// fails exactly when the rename would change the owner.
#[cfg(unix)]
fn keep_owner(file: &File, metadata: &fs::Metadata) -> Result<(), Error> {
    use std::os::unix::fs::MetadataExt;
    std::os::unix::fs::fchown(file, Some(metadata.uid()), Some(metadata.gid()))
}

#[cfg(not(unix))]
fn keep_owner(_file: &File, _metadata: &fs::Metadata) -> Result<(), Error> {
    Ok(())
}

/// A small file written whole - a checksum file - beside its target, then moved
/// there, overwriting only when `replacing`.
pub fn write_whole(dest: &Path, content: &[u8], replacing: bool) -> Result<(), Error> {
    let (temp, mut file) = temp_beside(dest)?;
    if let Err(e) = file.write_all(content).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = remove_file(&temp);
        return Err(e);
    }
    drop(file);
    super::transfer::place(&temp, dest, replacing)
}

/// A file beside `dest` to write into, renamed over it once complete. In the
/// same directory, so the final rename is atomic and cannot half-replace
/// anything; a temporary elsewhere would need copying back, which is what this
/// avoids.
///
/// Named after the file, shortened: the prefix and suffix would push a name
/// near the filesystem's limit past it, and every copy uses one of these.
/// Shortened in bytes, which the limit counts - 64 emoji characters are 256
/// bytes.
pub(crate) fn temp_beside(dest: &Path) -> Result<(PathBuf, File), Error> {
    const NAME_BYTES: usize = 64;
    let mut name = String::new();
    for character in dest.file_name().unwrap_or_default().to_string_lossy().chars() {
        if name.len() + character.len_utf8() > NAME_BYTES {
            break;
        }
        name.push(character);
    }
    for attempt in 0..1000u32 {
        let candidate = dest.with_file_name(format!(".{name}.fm84-{}-{attempt}", std::process::id()));
        match File::options().write(true).create_new(true).open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            // Ours, from a run killed partway. Skip it.
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(Error::new(ErrorKind::AlreadyExists, t!("Cannot make room beside {path}", path = dest.display())))
}

/// Remove a link in the way of a file about to be written at `dest`, so the
/// write replaces the link instead of following it. Anything else stays for the
/// write to handle.
pub(super) fn clear_link(dest: &Path) -> Result<(), Error> {
    match dest.symlink_metadata() {
        // On Windows a link to a directory is removed as a directory.
        Ok(metadata) if metadata.file_type().is_symlink() => remove_file(dest).or_else(|_| remove_dir(dest)),
        _ => Ok(()),
    }
}

/// Clear `dest` for a link about to be recreated: a file or link there is
/// removed. A directory is not - no link replaces a tree.
pub(super) fn clear_for_link(dest: &Path) -> Result<(), Error> {
    match dest.symlink_metadata() {
        Ok(metadata) if metadata.is_dir() => Err(Error::new(ErrorKind::AlreadyExists, t!("Cannot replace directory {path} with a link", path = dest.display()))),
        Ok(_) => clear_link(dest).and_then(|()| if path_exists(dest) { remove_file(dest) } else { Ok(()) }),
        Err(_) => Ok(()),
    }
}
