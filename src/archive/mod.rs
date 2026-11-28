//! Archives read as directories. A panel enters one by a path running through
//! it - `/home/me/photos.zip/2024/june` - so tabs, history, bookmarks and the
//! session file all keep plain paths, and only disk readers need to know part
//! of it lies inside a file.
//!
//! Read-only: nothing here writes into an archive.

#[cfg(test)]
pub mod fixtures;
mod index;
mod iso;
#[cfg(test)]
mod tests;
pub mod trash;

pub(crate) use index::inner_path;
pub use index::{Entry, EntryKind, Index};

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// The kinds of archive that can be entered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Zip,
    Tar,
    TarGz,
    TarZst,
    TarXz,
    TarBz2,
    SevenZ,
    /// A git commit - branch, tag or stash - as its tree was: a folder at `<top
    /// of the repository>/@git:<revision>`, which is not on disk.
    Git,
    /// The system trash, at `~/@trash`, which is not on disk either.
    Trash,
    /// A Debian package: an ar of tars, each tar a folder named after it.
    Deb,
    /// A CD or DVD image, ISO 9660, with Rock Ridge's or Joliet's long names.
    Iso,
}

/// Zips under other names: programs, books, comics and office documents.
/// Entered as zips, and read-only: rewriting would strip a signed .apk or
/// .jar's signature, and break the entry order an .epub requires.
const ZIP_ALIKES: &[&str] = &[".jar", ".war", ".apk", ".aab", ".xpi", ".whl", ".epub", ".cbz", ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp"];

/// Whether `path` is named as a plain .zip - one that can be written into.
pub fn named_zip(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.to_string_lossy().to_lowercase().ends_with(".zip"))
}

/// The prefix of a git commit folder's name, followed by the revision.
pub const GIT_PREFIX: &str = "@git:";

/// The folder for `revision` of the repository at `top`. A slash in a revision
/// (`feature/tabs`) would make two folders, so it is written `%2F`, and `%` as
/// `%25`.
pub fn git_folder(top: &Path, revision: &str) -> PathBuf {
    top.join(format!("{GIT_PREFIX}{}", revision.replace('%', "%25").replace('/', "%2F")))
}

/// The repository and revision a commit folder stands for.
pub fn git_revision(folder: &Path) -> Option<(PathBuf, String)> {
    let name = folder.file_name()?.to_str()?;
    let revision = name.strip_prefix(GIT_PREFIX).filter(|revision| !revision.is_empty())?;
    Some((folder.parent()?.to_path_buf(), revision.replace("%2F", "/").replace("%2f", "/").replace("%25", "%")))
}

/// An archive's kind, by its name. The name is only a claim: a non-archive
/// fails to read, and says so.
pub fn kind_of(path: &Path) -> Option<Kind> {
    if git_revision(path).is_some() {
        return Some(Kind::Git);
    }
    if trash::is_trash_folder(path) {
        return Some(Kind::Trash);
    }
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let named = |endings: &[&str]| endings.iter().any(|ending| name.ends_with(ending));
    if named(&[".zip"]) || named(ZIP_ALIKES) {
        Some(Kind::Zip)
    } else if named(&[".deb", ".udeb"]) {
        Some(Kind::Deb)
    } else if named(&[".iso"]) {
        Some(Kind::Iso)
    } else if named(&[".7z"]) {
        Some(Kind::SevenZ)
    } else if named(&[".tar.gz", ".tgz"]) {
        Some(Kind::TarGz)
    } else if named(&[".tar.zst", ".tzst"]) {
        Some(Kind::TarZst)
    } else if named(&[".tar.xz", ".txz"]) {
        Some(Kind::TarXz)
    } else if named(&[".tar.bz2", ".tbz2", ".tbz"]) {
        Some(Kind::TarBz2)
    } else if named(&[".tar"]) {
        Some(Kind::Tar)
    } else {
        None
    }
}

/// A path through an archive: the archive file, and the position inside it from
/// its root - empty for the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    pub archive: PathBuf,
    pub inner: PathBuf,
}

/// The archive `path` is in, or is. None for anything really on disk - a
/// directory, or a non-archive file - and for a path leading nowhere. It stats
/// its way up from `path` until something exists, so it belongs on a thread
/// wherever a dead mount could be in the way.
pub fn locate(path: &Path) -> Option<Located> {
    // A trailing separator - `box.zip/`, as directories are typed - would make
    // the disk say the archive is not a directory, and the climb pass it.
    // Rebuilt from its components, the path has none.
    let path: PathBuf = path.components().collect();
    let mut inner = Vec::new();
    let mut here = path.as_path();
    loop {
        // A commit folder is not on disk, but its repository is; nor is the
        // trash's.
        if (git_revision(here).is_some() && here.parent().is_some_and(Path::is_dir)) || trash::is_trash_folder(here) {
            return Some(Located {
                archive: here.to_path_buf(),
                inner: inner.iter().rev().collect(),
            });
        }
        match fs::metadata(here) {
            Ok(metadata) if metadata.is_file() && kind_of(here).is_some() => {
                return Some(Located {
                    archive: here.to_path_buf(),
                    inner: inner.iter().rev().collect(),
                });
            }
            // Something real and not an archive: nothing under it can be in
            // one.
            Ok(_) => return None,
            Err(_) => {}
        }
        inner.push(here.file_name()?.to_os_string());
        here = here.parent()?;
    }
}

/// Recently read indexes, so moving around inside a large .tar.gz does not
/// decompress it all each time. Keyed by the archive's size, modified time and
/// (on Unix) inode as well as its path: one rewritten since is reread. Time
/// alone is too coarse: a same-size rewrite within one clock tick keeps it.
/// Written by a rename, as fm84 and most tools do, it gets a new inode.
const CACHED: usize = 4;
type Key = (PathBuf, Option<SystemTime>, u64, u64);

#[cfg(unix)]
fn inode(metadata: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.ino()
}

#[cfg(not(unix))]
fn inode(_metadata: &fs::Metadata) -> u64 {
    0
}

/// Drop what is cached of `archive`, by whatever path it was read: it was just
/// written, and must be reread.
pub fn forget_index(archive: &Path) {
    let real = fs::canonicalize(archive).ok();
    CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|((path, ..), _)| path != archive && (real.is_none() || fs::canonicalize(path).ok() != real));
}
static CACHE: Mutex<Vec<(Key, Arc<Index>)>> = Mutex::new(Vec::new());

/// `archive`'s index, read on first request.
pub fn index(archive: &Path) -> io::Result<Arc<Index>> {
    let kind = kind_of(archive).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, t!("Not an archive: {path}", path = archive.display())))?;
    // A commit never changes; a branch moves, and is reread once it names
    // another commit. The trash changes whenever anything is trashed: reread
    // when its contents differ.
    if kind == Kind::Trash {
        let items = trash::list()?;
        let hash = items.iter().fold(items.len() as u64, |hash, item| {
            item.id
                .as_encoded_bytes()
                .iter()
                .fold(hash.wrapping_mul(31).wrapping_add(item.deleted as u64), |hash, &byte| hash.wrapping_mul(31).wrapping_add(u64::from(byte)))
        });
        let key = (archive.to_path_buf(), None, hash, items.len() as u64);
        if let Some((_, index)) = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().find(|(cached, _)| *cached == key) {
            return Ok(Arc::clone(index));
        }
        let index = Arc::new(Index::read_trash(&items));
        let mut cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.retain(|(cached, _)| cached.0 != key.0);
        cache.push((key, Arc::clone(&index)));
        if cache.len() > CACHED {
            cache.remove(0);
        }
        return Ok(index);
    }
    let (key, commit) = match git_revision(archive) {
        Some((top, revision)) => {
            let commit = crate::git::resolve(&top, &revision).map_err(io::Error::other)?;
            let hash = commit.bytes().fold(0u64, |hash, byte| hash.wrapping_mul(31).wrapping_add(u64::from(byte)));
            ((archive.to_path_buf(), None, hash, 0), Some((top, commit)))
        }
        None => {
            let metadata = fs::metadata(archive)?;
            ((archive.to_path_buf(), metadata.modified().ok(), metadata.len(), inode(&metadata)), None)
        }
    };
    if let Some((_, index)) = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().find(|(cached, _)| *cached == key) {
        return Ok(Arc::clone(index));
    }
    // Read without holding the lock: another archive requested meanwhile need
    // not wait for this one.
    let index = Arc::new(match commit {
        Some((top, commit)) => Index::read_git(&top, &commit)?,
        None => Index::read(archive, kind)?,
    });
    let mut cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.retain(|(cached, _)| cached.0 != key.0);
    cache.push((key, Arc::clone(&index)));
    if cache.len() > CACHED {
        cache.remove(0);
    }
    Ok(index)
}

/// The entry a path names, for callers with only the path: the preview, detail
/// lines, clash question. None when it is not through an archive, or names
/// nothing in it.
pub fn entry_at(path: &Path) -> Option<(Arc<Index>, usize)> {
    let located = locate(path)?;
    let index = index(&located.archive).ok()?;
    let at = index.find(&located.inner)?;
    Some((index, at))
}

/// A link's target, from the bytes an archive stores for it.
pub fn link_target(bytes: &[u8]) -> PathBuf {
    index::path_from_bytes(bytes)
}

/// How the archive's entries are read.
fn open(archive: &Path) -> io::Result<BufReader<File>> {
    Ok(BufReader::new(File::open(archive)?))
}

pub(crate) fn zip_error(error: zip::result::ZipError) -> io::Error {
    match error {
        zip::result::ZipError::Io(error) => error,
        zip::result::ZipError::UnsupportedArchive(zip::result::ZipError::PASSWORD_REQUIRED) => encrypted(),
        zip::result::ZipError::InvalidPassword => wrong_password(),
        other => io::Error::new(io::ErrorKind::InvalidData, other.to_string()),
    }
}

/// What an entry visit asks for next.
pub enum Next {
    /// The next one.
    Go,
    /// This one again from its start - after freeing disk space, say.
    Again,
    /// No more.
    Stop,
}

/// An archive needing a password fm84 lacks - none given, or a wrong one.
/// Carried inside an io::Error, so callers can tell it from other failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Locked {
    pub wrong: bool,
}

impl std::fmt::Display for Locked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.wrong { t!("Wrong password") } else { t!("Encrypted: it needs its password") })
    }
}

impl std::error::Error for Locked {}

/// The Locked inside an error, if any.
pub fn locked(error: &io::Error) -> Option<Locked> {
    error.get_ref().and_then(|inner| inner.downcast_ref::<Locked>()).copied()
}

fn encrypted() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, Locked { wrong: false })
}

fn wrong_password() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, Locked { wrong: true })
}

/// Passwords given this run, by archive. Kept in memory only, and forgotten
/// when found wrong.
static PASSWORDS: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

/// The archive itself, however its path is spelled: a link to it, or a
/// non-canonical path, finds the same password. One not yet made (Pack sets the
/// password before the job writes it) is keyed by its future directory, so the
/// key matches once it exists.
fn password_key(archive: &Path) -> PathBuf {
    fs::canonicalize(archive)
        .or_else(|_| match (archive.parent(), archive.file_name()) {
            (Some(dir), Some(name)) => fs::canonicalize(dir).map(|dir| dir.join(name)),
            _ => Err(io::Error::from(io::ErrorKind::NotFound)),
        })
        .unwrap_or_else(|_| archive.to_path_buf())
}

pub fn set_password(archive: &Path, password: &str) {
    let key = password_key(archive);
    let mut passwords = PASSWORDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    passwords.retain(|(path, _)| *path != key);
    passwords.push((key, password.to_string()));
}

pub fn password(archive: &Path) -> Option<String> {
    let key = password_key(archive);
    PASSWORDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().find(|(path, _)| *path == key).map(|(_, password)| password.clone())
}

pub fn forget_password(archive: &Path) {
    let key = password_key(archive);
    PASSWORDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|(path, _)| *path != key);
}

/// `error` unchanged, forgetting the password it was read with if that was
/// wrong, so the next try asks again.
fn forgetting(archive: &Path, error: io::Error) -> io::Error {
    if locked(&error).is_some_and(|locked| locked.wrong) {
        forget_password(archive);
    }
    error
}

/// The 7z password for `archive`, if any.
pub(crate) fn sevenz_password(archive: &Path) -> sevenz_rust2::Password {
    password(archive).map_or_else(sevenz_rust2::Password::empty, |password| sevenz_rust2::Password::from(password.as_str()))
}

/// Whether `archive` is a kind that can be encrypted: a zip or 7z. Decided by
/// name, so a tar - whose index needs a full read, too slow for the UI thread
/// asking - is never read for it.
fn lockable(archive: &Path) -> bool {
    matches!(kind_of(archive), Some(Kind::Zip | Kind::SevenZ))
}

/// Whether the entries at `inners`, or anything under them, need a password
/// fm84 lacks - all of a 7z that will not list its names without one. False for
/// an archive otherwise unreadable.
pub fn needs_password(archive: &Path, inners: &[PathBuf]) -> bool {
    if !lockable(archive) || password(archive).is_some() {
        return false;
    }
    let index = match index(archive) {
        Ok(index) => index,
        Err(error) => return locked(&error).is_some(),
    };
    inners.iter().any(|inner| index.subtree(inner).into_iter().any(|at| index.entry(at).encrypted))
}

/// Whether the stored password opens a zip, tried on one encrypted entry -
/// which checks it from the entry header, before reading a byte. A wrong one is
/// forgotten and reported. A 7z needs no such check: reading with a wrong
/// password fails by itself.
pub fn check_password(archive: &Path) -> io::Result<()> {
    let Some(password) = password(archive).filter(|_| kind_of(archive) == Some(Kind::Zip)) else {
        return Ok(());
    };
    let index = index(archive)?;
    let Some(position) = index.subtree(Path::new("")).into_iter().map(|at| index.entry(at)).find(|entry| entry.encrypted).and_then(|entry| entry.position) else {
        return Ok(());
    };
    let mut zip = zip::ZipArchive::new(open(archive)?).map_err(zip_error)?;
    match zip.by_index_decrypt(position, password.as_bytes()) {
        Ok(_) => Ok(()),
        Err(error) => Err(forgetting(archive, zip_error(error))),
    }
}

/// Whether anything in `archive` is encrypted.
pub fn is_encrypted(archive: &Path) -> bool {
    lockable(archive) && index(archive).is_ok_and(|index| index.subtree(Path::new("")).into_iter().any(|at| index.entry(at).encrypted))
}

pub(crate) fn sevenz_error(error: sevenz_rust2::Error) -> io::Error {
    match error {
        sevenz_rust2::Error::Io(error, _) | sevenz_rust2::Error::FileOpen(error, _) => error,
        // Built without AES, an encrypted 7z reads as one using an unknown
        // method: true, but unhelpful.
        sevenz_rust2::Error::PasswordRequired => encrypted(),
        sevenz_rust2::Error::MaybeBadPassword(_) => wrong_password(),
        other => io::Error::new(io::ErrorKind::InvalidData, other.to_string()),
    }
}

/// Give each entry at `positions` its contents, or why they cannot be read. In
/// the given order for a zip, which reads any entry directly; in the archive's
/// order for a tar or 7z, which must be read from the start to reach one (a 7z
/// block by block). For those, Again makes another pass for the entries asked
/// to be reread.
pub fn read_entries(archive: &Path, kind: Kind, positions: &[usize], visit: &mut dyn FnMut(usize, io::Result<&mut dyn Read>) -> Next) -> io::Result<()> {
    match kind {
        Kind::Zip => {
            let mut zip = zip::ZipArchive::new(open(archive)?).map_err(zip_error)?;
            let password = password(archive);
            for &position in positions {
                loop {
                    let opened = match &password {
                        Some(password) => zip.by_index_decrypt(position, password.as_bytes()),
                        None => zip.by_index(position),
                    };
                    let next = match opened {
                        Ok(mut file) => visit(position, Ok(&mut file)),
                        Err(error) => visit(position, Err(forgetting(archive, zip_error(error)))),
                    };
                    match next {
                        Next::Go => break,
                        Next::Again => {}
                        Next::Stop => return Ok(()),
                    }
                }
            }
            Ok(())
        }
        Kind::SevenZ => read_7z_entries(archive, positions, visit),
        Kind::Git => read_git_entries(archive, positions, visit),
        Kind::Trash => read_trash_entries(archive, positions, visit),
        Kind::Deb | Kind::Iso => read_piece_entries(archive, positions, visit),
        _ => walk_tar(&|| tar_reader(archive, kind), positions.iter().map(|&position| (position, position)).collect(), visit).map(drop),
    }
}

/// Read through a tar from the start - `open` provides it, again from the start
/// for rereads - giving `visit` each wanted entry: `wanted` maps tar positions
/// to known positions. True when `visit` said stop.
fn walk_tar(open: &dyn Fn() -> io::Result<Box<dyn Read>>, mut wanted: std::collections::BTreeMap<usize, usize>, visit: &mut dyn FnMut(usize, io::Result<&mut dyn Read>) -> Next) -> io::Result<bool> {
    while !wanted.is_empty() {
        let mut again = std::collections::BTreeMap::new();
        let mut tar = tar::Archive::new(open()?);
        for (ordinal, entry) in tar.entries()?.enumerate() {
            let Some(&position) = wanted.get(&ordinal) else {
                continue;
            };
            let next = match entry {
                Ok(mut entry) => visit(position, Ok(&mut entry)),
                // The rest of the stream is lost with it.
                Err(error) => {
                    visit(position, Err(error));
                    return Ok(true);
                }
            };
            match next {
                Next::Go => {}
                Next::Again => {
                    again.insert(ordinal, position);
                }
                Next::Stop => return Ok(true),
            }
            wanted.remove(&ordinal);
            if wanted.is_empty() {
                break;
            }
        }
        // Requested but never met: the archive changed underneath, or is
        // truncated. Nothing more can be read from it.
        for (_, position) in std::mem::take(&mut wanted) {
            let missing = io::Error::new(io::ErrorKind::UnexpectedEof, t!("The archive ends before it"));
            if let Next::Stop = visit(position, Err(missing)) {
                return Ok(true);
            }
        }
        wanted = again;
    }
    Ok(false)
}

/// read_entries for a .deb or .iso, whose files are extents of the archive file
/// located by the index: read from there, or from the .deb tar holding them -
/// each tar read once for everything wanted from it.
fn read_piece_entries(archive: &Path, positions: &[usize], visit: &mut dyn FnMut(usize, io::Result<&mut dyn Read>) -> Next) -> io::Result<()> {
    use index::Piece;
    let index = index(archive)?;
    // Each tar by position, with what is wanted from it.
    type Wanted = std::collections::BTreeMap<usize, usize>;
    let mut tars: Vec<((u64, u64, Kind), Wanted)> = Vec::new();
    for &position in positions {
        match index.piece(position) {
            Some(Piece::Spans(spans)) => loop {
                let next = match spans_reader(archive, spans) {
                    Ok(mut reader) => visit(position, Ok(&mut reader)),
                    Err(error) => visit(position, Err(error)),
                };
                match next {
                    Next::Go => break,
                    Next::Again => {}
                    Next::Stop => return Ok(()),
                }
            },
            Some(&Piece::InTar { at, length, kind, ordinal }) => match tars.iter_mut().find(|(tar, _)| *tar == (at, length, kind)) {
                Some((_, wanted)) => {
                    wanted.insert(ordinal, position);
                }
                None => tars.push(((at, length, kind), [(ordinal, position)].into())),
            },
            None => {
                if let Next::Stop = visit(position, Err(io::Error::new(io::ErrorKind::NotFound, t!("The archive ends before it")))) {
                    return Ok(());
                }
            }
        }
    }
    for ((at, length, kind), wanted) in tars {
        if walk_tar(&|| decompressed(piece_reader(archive, at, length)?, kind), wanted, visit)? {
            return Ok(());
        }
    }
    Ok(())
}

/// The `length` bytes of `archive` from `at`.
pub(crate) fn piece_reader(archive: &Path, at: u64, length: u64) -> io::Result<BufReader<io::Take<File>>> {
    use io::Seek;
    let mut file = File::open(archive)?;
    file.seek(io::SeekFrom::Start(at))?;
    Ok(BufReader::new(file.take(length)))
}

/// Extents of `archive` read in turn as one file: a disc image can store a file
/// in several.
fn spans_reader(archive: &Path, spans: &[(u64, u64)]) -> io::Result<Box<dyn Read>> {
    let mut reader: Box<dyn Read> = Box::new(io::empty());
    for &(at, length) in spans {
        reader = Box::new(reader.chain(piece_reader(archive, at, length)?));
    }
    Ok(reader)
}

/// The trash's contents, each file read from where the trash stores it.
fn read_trash_entries(archive: &Path, positions: &[usize], visit: &mut dyn FnMut(usize, io::Result<&mut dyn Read>) -> Next) -> io::Result<()> {
    let index = index(archive)?;
    for &position in positions {
        loop {
            let opened = index.real(position).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, t!("No longer in the trash"))).and_then(File::open);
            let next = match opened {
                Ok(mut file) => visit(position, Ok(&mut file)),
                Err(error) => visit(position, Err(error)),
            };
            match next {
                Next::Go => break,
                Next::Again => {}
                Next::Stop => return Ok(()),
            }
        }
    }
    Ok(())
}

/// read_entries for a git commit: each file read from the repository by
/// its object, in the requested order.
fn read_git_entries(archive: &Path, positions: &[usize], visit: &mut dyn FnMut(usize, io::Result<&mut dyn Read>) -> Next) -> io::Result<()> {
    let index = index(archive)?;
    let (top, _) = git_revision(archive).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, t!("Not an archive: {path}", path = archive.display())))?;
    for &position in positions {
        loop {
            let next = match index.object(position).map(|object| crate::git::blob(&top, object)) {
                Some(Ok(mut child)) => {
                    let mut stdout = child.stdout.take().expect("piped");
                    let next = visit(position, Ok(&mut stdout));
                    // Unless read to the end, git would block writing the rest.
                    drop(stdout);
                    let _ = child.wait();
                    next
                }
                Some(Err(error)) => visit(position, Err(error)),
                None => visit(position, Err(io::Error::new(io::ErrorKind::NotFound, t!("The archive ends before it")))),
            };
            match next {
                Next::Go => break,
                Next::Again => {}
                Next::Stop => return Ok(()),
            }
        }
    }
    Ok(())
}

/// read_entries for a 7z. The archive yields entries in its own order, each by
/// reference into its entry list, which identifies it. Each block shares one
/// stream: an entry not read to its end (unwanted, or cut short by a failure)
/// is skipped over, or the next would start mid-entry.
fn read_7z_entries(archive: &Path, positions: &[usize], visit: &mut dyn FnMut(usize, io::Result<&mut dyn Read>) -> Next) -> io::Result<()> {
    let mut pending: std::collections::BTreeSet<usize> = positions.iter().copied().collect();
    while !pending.is_empty() {
        let mut again = std::collections::BTreeSet::new();
        let mut reader = sevenz_rust2::ArchiveReader::new(open(archive)?, sevenz_password(archive)).map_err(|error| forgetting(archive, sevenz_error(error)))?;
        let (base, count) = (reader.archive().files.as_ptr() as usize, reader.archive().files.len());
        let mut stopped = false;
        let walked = reader.for_each_entries(|entry, contents| {
            let position = (entry as *const sevenz_rust2::ArchiveEntry as usize).wrapping_sub(base) / std::mem::size_of::<sevenz_rust2::ArchiveEntry>();
            if position < count && pending.remove(&position) {
                match visit(position, Ok(&mut *contents)) {
                    Next::Go => {}
                    Next::Again => {
                        again.insert(position);
                    }
                    Next::Stop => {
                        stopped = true;
                        return Ok(false);
                    }
                }
            }
            io::copy(contents, &mut io::sink())?;
            Ok(!pending.is_empty())
        });
        if stopped {
            return Ok(());
        }
        // The rest was unreachable: an undecodable block, an unsupported
        // method, or a missing password.
        if let Err(error) = walked {
            let error = forgetting(archive, sevenz_error(error));
            for position in std::mem::take(&mut pending) {
                if let Next::Stop = visit(position, Err(io::Error::new(error.kind(), error.to_string()))) {
                    return Ok(());
                }
            }
        }
        for position in std::mem::take(&mut pending) {
            let missing = io::Error::new(io::ErrorKind::UnexpectedEof, t!("The archive ends before it"));
            if let Next::Stop = visit(position, Err(missing)) {
                return Ok(());
            }
        }
        pending = again;
    }
    Ok(())
}

/// A tar read through its compressor. Each reads past the end of its first
/// stream: files concatenated, as pigz, pzstd and pbzip2 write them, form one
/// archive.
pub(crate) fn tar_reader(archive: &Path, kind: Kind) -> io::Result<Box<dyn Read>> {
    decompressed(open(archive)?, kind)
}

/// A tar's bytes from `file`, decompressed as `kind` says.
pub(crate) fn decompressed<R: io::BufRead + 'static>(file: R, kind: Kind) -> io::Result<Box<dyn Read>> {
    Ok(match kind {
        Kind::TarGz => Box::new(flate2::read::MultiGzDecoder::new(file)),
        Kind::TarZst => Box::new(ZstdFrames::new(file)?),
        Kind::TarXz => Box::new(lzma_rust2::XzReader::new(file, true)),
        Kind::TarBz2 => Box::new(bzip2::read::MultiBzDecoder::new(file)),
        _ => Box::new(file),
    })
}

/// zstd, frame after frame until the input ends. ruzstd's own reader stops
/// after the first.
struct ZstdFrames<R: io::BufRead> {
    frame: Option<ruzstd::decoding::StreamingDecoder<R, ruzstd::decoding::FrameDecoder>>,
}

impl<R: io::BufRead> ZstdFrames<R> {
    fn new(source: R) -> io::Result<Self> {
        Ok(ZstdFrames {
            frame: Some(ruzstd::decoding::StreamingDecoder::new(source).map_err(io::Error::other)?),
        })
    }
}

impl<R: io::BufRead> Read for ZstdFrames<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let Some(frame) = &mut self.frame else {
                return Ok(0);
            };
            let read = frame.read(buf)?;
            if read > 0 || buf.is_empty() {
                return Ok(read);
            }
            let (mut source, decoder) = self.frame.take().expect("matched above").into_parts();
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.frame = Some(ruzstd::decoding::StreamingDecoder::new_with_decoder(source, decoder).map_err(io::Error::other)?);
        }
    }
}

/// A directory for archive entries extracted for viewing or for other programs,
/// emptied when fm84 quits. Each gets its own, so same-named entries never
/// collide.
pub fn scratch_dir() -> io::Result<PathBuf> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = scratch_root().join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn scratch_root() -> PathBuf {
    std::env::temp_dir().join(format!("fm84-{}", std::process::id()))
}

/// Remove what scratch_dir made. On Unix a program still holding a file there
/// keeps what it opened; on Windows held files are left behind.
pub fn clean_scratch() {
    let _ = fs::remove_dir_all(scratch_root());
}
