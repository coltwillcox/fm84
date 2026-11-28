//! Writing into an archive - copying or moving in, deleting, creating - by
//! rewriting the archive beside itself and moving it into place whole, as Pack
//! does. Kept entries are carried over as they are: a zip's copied still
//! compressed, a tar's with their headers, a 7z's streamed out of the old one
//! as the new one is written. A cancel or failure leaves the archive unchanged.

use super::pack::{Compressor, Counted, Lazy, MemberKind, PackPlan, Shared, append_tar, append_zip, gather_7z, plan_named, sevenz_mode, sevenz_writer, text_name, zip_time};
use super::transfer::place;
use super::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

/// What changes in an archive. Every path is from its root.
#[derive(Clone, Debug, Default)]
pub struct Repack {
    /// Removed, with everything under them.
    pub remove: Vec<PathBuf>,
    /// Added from disk: each source, and its name inside.
    pub add: Vec<(PathBuf, PathBuf)>,
    /// Created empty: a directory, or a file.
    pub make: Vec<(PathBuf, bool)>,
}

/// The format an archive is rewritten in, or why it cannot be: a git commit is
/// history.
pub fn writable_format(archive: &Path) -> Result<PackFormat, String> {
    PackFormat::of(archive).ok_or_else(|| t!("Archives are read-only").to_string())
}

/// Everything a rewrite needs, worked out before writing a byte.
pub struct RepackPlan {
    /// The archive itself, not a link to it.
    archive: PathBuf,
    format: PackFormat,
    remove: Vec<PathBuf>,
    /// Archive files that incoming files replace.
    replaced: HashSet<PathBuf>,
    /// Removed tar entries that remaining hard links name: each mapped to the
    /// first such link, which takes over its contents.
    heirs: HashMap<PathBuf, PathBuf>,
    added: PackPlan,
    make: Vec<(PathBuf, bool)>,
    /// The password an encrypted archive is opened with and new entries are
    /// encrypted with.
    password: Option<String>,
    /// The bar's total: kept files plus incoming ones.
    pub bytes: u64,
}

impl RepackPlan {
    /// Whether the entry at `path` (None for a name fm84 will not take as a
    /// path, kept as is) is dropped from the rewritten archive.
    fn drops(&self, path: Option<&Path>) -> bool {
        path.is_some_and(|path| !path.as_os_str().is_empty() && (self.replaced.contains(path) || self.remove.iter().any(|removed| path.starts_with(removed))))
    }
}

/// Plan a rewrite. Incoming files are walked as Pack walks them, and each name
/// already in the archive is asked about like a copy: a file over a file
/// replaced, kept, or kept both; a directory over a directory merged. A file
/// and a directory in each other's place are a failure, skipped. None when
/// cancelled.
pub fn plan_repack(archive: &Path, edits: &Repack, report: Report<'_>) -> Result<Option<RepackPlan>, Error> {
    let format = writable_format(archive).map_err(|message| Error::new(ErrorKind::Unsupported, message))?;
    // Through a link, the link's target is what gets written.
    let archive = fs::canonicalize(archive)?;
    let index = crate::archive::index(&archive)?;
    // New entries use the old ones' password: a wrong one would leave the
    // archive under two. Tried before asking anything.
    let password = if crate::archive::is_encrypted(&archive) {
        crate::archive::check_password(&archive)?;
        crate::archive::password(&archive)
    } else {
        None
    };
    let Some(mut added) = plan_named(&edits.add, &archive, format, None, report)? else {
        return Ok(None);
    };
    let incoming: HashSet<PathBuf> = added.members.iter().map(|member| member.name.clone()).collect();
    let mut replaced = HashSet::new();
    let mut blocked: Vec<PathBuf> = Vec::new();
    for member in &mut added.members {
        // Already dropped, two incoming with one name: nothing to ask.
        if member.left_out.get() {
            continue;
        }
        if blocked.iter().any(|dir| member.name.starts_with(dir)) {
            member.left_out.set(true);
            continue;
        }
        let Some(at) = index.find(&member.name) else {
            continue;
        };
        let there_dir = index.entry(at).kind == crate::archive::EntryKind::Dir;
        let coming_dir = matches!(member.kind, MemberKind::Dir);
        let dest = archive.join(&member.name);
        match (coming_dir, there_dir) {
            (true, true) => member.in_place.set(true),
            (false, false) => match report.exists(&member.path, &dest) {
                Clash::Replace => {
                    replaced.insert(member.name.clone());
                }
                Clash::Keep => member.left_out.set(true),
                Clash::KeepBoth => member.name = free_name_among(&member.name, |name| index.find(name).is_some() || incoming.contains(name)),
                Clash::Abort => return Ok(None),
            },
            (coming_dir, _) => {
                let message = if coming_dir {
                    t!("Cannot replace file {path} with a directory", path = dest.display())
                } else {
                    t!("Cannot replace directory {path} with a file", path = dest.display())
                };
                attempt(&member.path, report, |_| -> Result<(), Error> { Err(Error::new(ErrorKind::AlreadyExists, message.clone())) })?;
                member.left_out.set(true);
                if coming_dir {
                    blocked.push(member.name.clone());
                }
            }
        }
    }
    for (name, _) in &edits.make {
        if index.find(name).is_some() {
            return Err(Error::new(ErrorKind::AlreadyExists, t!("Already exists: {name}", name = name.display())));
        }
    }
    let mut plan = RepackPlan {
        password,
        archive,
        format,
        remove: edits.remove.clone(),
        replaced,
        heirs: HashMap::new(),
        added,
        make: edits.make.clone(),
        bytes: 0,
    };
    // Hard links in the tar's order, the first remaining one taking each
    // removed target.
    let mut links: Vec<&crate::archive::Entry> = index.subtree(Path::new("")).into_iter().map(|at| index.entry(at)).filter(|entry| entry.kind == crate::archive::EntryKind::HardLink).collect();
    links.sort_by_key(|entry| entry.position);
    for link in links {
        if let Some(target) = &link.link
            && plan.drops(Some(target))
            && !plan.drops(Some(&link.path))
            && !plan.heirs.contains_key(target)
        {
            plan.heirs.insert(target.clone(), link.path.clone());
        }
    }
    let kept: u64 = index
        .subtree(Path::new(""))
        .into_iter()
        .map(|at| index.entry(at))
        .filter(|entry| entry.kind == crate::archive::EntryKind::File && (!plan.drops(Some(&entry.path)) || plan.heirs.contains_key(&entry.path)))
        .map(|entry| entry.size)
        .sum();
    let coming: u64 = plan.added.members.iter().filter(|member| matches!(member.kind, MemberKind::File) && !member.left_out.get()).map(|member| member.metadata.len()).sum();
    plan.bytes = kept + coming;
    Ok(Some(plan))
}

/// Rewrite the archive per `plan` and move it into place - and for a move,
/// remove what went in from disk once it is there.
pub fn repack(plan: &RepackPlan, move_after: bool, report: Report<'_>) -> Result<Transfer, Error> {
    let archive = &plan.archive;
    let (temp, file) = temp_beside(archive)?;
    // Its permissions, so a shared archive stays shared.
    if let Ok(metadata) = fs::metadata(archive) {
        let _ = fs::set_permissions(&temp, metadata.permissions());
    }
    let cancelled = Cell::new(false);
    let shared = RefCell::new(report);
    let level = PackLevel::Normal;
    let written = match plan.format {
        PackFormat::Zip => rezip(plan, file, level, &shared, &cancelled),
        PackFormat::SevenZ => re7z(plan, file, level, &shared, &cancelled),
        format => Compressor::new(file, format, level).and_then(|compressor| retar(plan, compressor, &shared, &cancelled)).and_then(Compressor::finish),
    };
    let report = shared.into_inner();
    match written.and_then(|file| file.sync_all()) {
        Ok(()) => {
            place(&temp, archive, true)?;
            crate::archive::forget_index(archive);
            if move_after { remove_packed(&plan.added, report) } else { Ok(Transfer::Done) }
        }
        Err(error) => {
            let _ = remove_file(&temp);
            if cancelled.get() { Ok(Transfer::Cancelled) } else { Err(error) }
        }
    }
}

fn now() -> std::time::SystemTime {
    std::time::SystemTime::now()
}

/// The mode for a directory or file created in an archive.
fn made_mode(is_dir: bool) -> u32 {
    if is_dir { 0o755 } else { 0o644 }
}

/// Count bytes onto the bar; false when it says stop, which is then remembered.
fn advance(report: &Shared<'_, '_>, cancelled: &Cell<bool>, bytes: u64) -> Result<(), Error> {
    if report.borrow_mut().step(Step::Advanced(bytes)) {
        Ok(())
    } else {
        cancelled.set(true);
        Err(Error::other("Cancelled"))
    }
}

/// A tar rewritten: each kept entry with its header - owner, mode, time, both
/// kinds of link - then what comes in.
fn retar(plan: &RepackPlan, compressor: Compressor, report: &Shared<'_, '_>, cancelled: &Cell<bool>) -> Result<Compressor, Error> {
    let mut tar = tar::Builder::new(compressor);
    tar.follow_symlinks(false);
    let mut old = tar::Archive::new(crate::archive::tar_reader(&plan.archive, plan.format.kind())?);
    for entry in old.entries()? {
        let mut entry = entry?;
        let raw = entry.path_bytes().into_owned();
        let inner = crate::archive::inner_path(&raw);
        let mut header = entry.header().clone();
        // Removed, but named by a remaining hard link: its contents go in here,
        // under that link's name.
        if plan.drops(inner.as_deref()) {
            let Some(heir) = inner.as_ref().and_then(|inner| plan.heirs.get(inner)) else {
                continue;
            };
            if header.entry_type() == tar::EntryType::GNUSparse {
                header.set_entry_type(tar::EntryType::Regular);
            }
            let size = entry.size();
            header.set_size(size);
            tar.append_data(&mut header, heir, Counted::new(&mut entry, size, report, cancelled))?;
            continue;
        }
        // A link to a removed entry: the heir already has the contents, and the
        // rest point to it.
        if header.entry_type() == tar::EntryType::Link
            && let Some(heir) = entry.link_name_bytes().and_then(|bytes| crate::archive::inner_path(&bytes)).and_then(|target| plan.heirs.get(&target))
        {
            if inner.as_ref() != Some(heir) {
                tar.append_link(&mut header, crate::archive::link_target(&raw), heir)?;
            }
            continue;
        }
        // Named and sized fully in its own header - almost always - it is
        // copied byte for byte, along with names fm84 would not take as paths.
        // A size in a pax record, as past 8 GiB, is not in the header: copied
        // as is, the file would go in empty.
        let link = entry.link_name_bytes().map(|bytes| bytes.into_owned());
        let fits = *header.path_bytes() == *raw && link.as_deref() == header.link_name_bytes().as_deref() && header.entry_size().ok() == Some(entry.size());
        if fits && header.entry_type() != tar::EntryType::GNUSparse {
            let size = header.entry_size()?;
            tar.append(&header, Counted::new(&mut entry, size, report, cancelled))?;
            continue;
        }
        let path = crate::archive::link_target(&raw);
        match header.entry_type() {
            tar::EntryType::Symlink | tar::EntryType::Link => {
                let target = entry.link_name_bytes().map(|bytes| crate::archive::link_target(&bytes)).unwrap_or_default();
                tar.append_link(&mut header, &path, &target)?;
            }
            kind => {
                // A sparse file is read out whole and written back as one.
                if kind == tar::EntryType::GNUSparse {
                    header.set_entry_type(tar::EntryType::Regular);
                }
                let size = entry.size();
                header.set_size(size);
                tar.append_data(&mut header, &path, Counted::new(&mut entry, size, report, cancelled))?;
            }
        }
    }
    append_tar(&mut tar, &plan.added.members, report, cancelled)?;
    for (name, is_dir) in &plan.make {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(if *is_dir { tar::EntryType::Directory } else { tar::EntryType::Regular });
        header.set_mode(made_mode(*is_dir));
        header.set_mtime(now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs()));
        header.set_size(0);
        // Owned by whoever makes it, as for files added from disk.
        #[cfg(unix)]
        {
            // SAFETY: getuid and getgid cannot fail and touch nothing.
            let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
            header.set_uid(u64::from(uid));
            header.set_gid(u64::from(gid));
        }
        tar.append_data(&mut header, name, io::empty())?;
    }
    tar.into_inner()
}

/// A zip rewritten: each kept entry copied as stored, still compressed or
/// encrypted, then what comes in.
fn rezip(plan: &RepackPlan, file: File, level: PackLevel, report: &Shared<'_, '_>, cancelled: &Cell<bool>) -> Result<File, Error> {
    use zip::write::SimpleFileOptions;
    let zip_error = crate::archive::zip_error;
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
    let mut old = zip::ZipArchive::new(io::BufReader::new(File::open(&plan.archive)?)).map_err(zip_error)?;
    for position in 0..old.len() {
        let entry = old.by_index_raw(position).map_err(zip_error)?;
        if plan.drops(crate::archive::inner_path(entry.name_raw()).as_deref()) {
            continue;
        }
        let size = if entry.is_file() { entry.size() } else { 0 };
        zip.raw_copy_file(entry).map_err(zip_error)?;
        advance(report, cancelled, size)?;
    }
    append_zip(&mut zip, &plan.added.members, level, plan.password.as_deref(), report, cancelled)?;
    for (name, is_dir) in &plan.make {
        let mut options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).unix_permissions(made_mode(*is_dir));
        if let Some(time) = zip_time(now()) {
            options = options.last_modified_time(time);
        }
        if *is_dir {
            zip.add_directory(text_name(name), options).map_err(zip_error)?;
        } else {
            zip.start_file(text_name(name), options).map_err(zip_error)?;
        }
    }
    zip.finish().map_err(zip_error)?.into_inner().map_err(io::IntoInnerError::into_error)
}

/// A 7z rewritten, solid as Pack makes one: kept entries read from the old one
/// on its own thread into the new one's stream as each is reached, then what
/// comes in.
fn re7z(plan: &RepackPlan, file: File, level: PackLevel, report: &Shared<'_, '_>, cancelled: &Cell<bool>) -> Result<File, Error> {
    use sevenz_rust2::{ArchiveEntry, SourceReader};
    let sevenz_error = crate::archive::sevenz_error;
    let reader = sevenz_rust2::ArchiveReader::new(io::BufReader::new(File::open(&plan.archive)?), crate::archive::sevenz_password(&plan.archive)).map_err(sevenz_error)?;
    let old: Vec<ArchiveEntry> = reader.archive().files.clone();
    drop(reader);

    let mut writer = sevenz_writer(file, level, plan.password.as_deref())?;
    let (sender, receiver) = mpsc::sync_channel(8);
    let feed = Feed { receiver, chunk: RefCell::new((Vec::new(), 0)) };
    let mut entries = Vec::new();
    let mut sources: Vec<SourceReader<Lazy<'_, '_, '_, '_>>> = Vec::new();
    let mut streamed = Vec::new();
    for (position, was) in old.iter().enumerate() {
        // What an earlier update deleted: dropped now too.
        if was.is_anti_item || plan.drops(crate::archive::inner_path(was.name.replace('\\', "/").as_bytes()).as_deref()) {
            continue;
        }
        let mut entry = if was.is_directory { ArchiveEntry::new_directory(&was.name) } else { ArchiveEntry::new_file(&was.name) };
        entry.has_last_modified_date = was.has_last_modified_date;
        entry.last_modified_date = was.last_modified_date;
        entry.has_creation_date = was.has_creation_date;
        entry.creation_date = was.creation_date;
        entry.has_access_date = was.has_access_date;
        entry.access_date = was.access_date;
        entry.has_windows_attributes = was.has_windows_attributes;
        entry.windows_attributes = was.windows_attributes;
        if was.is_directory {
            writer.push_archive_entry(entry, None::<&[u8]>).map_err(sevenz_error)?;
        } else if was.has_stream && was.size > 0 {
            streamed.push(position);
            entries.push(entry);
            sources.push(SourceReader::new(Lazy::Old(Fed {
                feed: &feed,
                position,
                left: was.size,
                report,
                cancelled,
            })));
        } else {
            entries.push(entry);
            sources.push(SourceReader::new(Lazy::Bytes(io::Cursor::new(Vec::new()))));
        }
    }
    gather_7z(&mut writer, &plan.added.members, report, cancelled, &mut entries, &mut sources)?;
    for (name, is_dir) in &plan.make {
        let name = text_name(name);
        let mut entry = if *is_dir { ArchiveEntry::new_directory(&name) } else { ArchiveEntry::new_file(&name) };
        if let Ok(time) = sevenz_rust2::NtTime::try_from(now()) {
            entry.last_modified_date = time;
            entry.has_last_modified_date = true;
        }
        if cfg!(unix) {
            sevenz_mode(&mut entry, made_mode(*is_dir), *is_dir);
        }
        if *is_dir {
            writer.push_archive_entry(entry, None::<&[u8]>).map_err(sevenz_error)?;
        } else {
            entries.push(entry);
            sources.push(SourceReader::new(Lazy::Bytes(io::Cursor::new(Vec::new()))));
        }
    }

    let archive = plan.archive.clone();
    let reading = std::thread::spawn(move || feed_7z(&archive, &streamed, &sender));
    let pushed = if entries.is_empty() { Ok(()) } else { writer.push_archive_entries(entries, sources).map(|_| ()).map_err(sevenz_error) };
    // Done, the feed is dropped, and the thread stops at its next send.
    drop(feed);
    let _ = reading.join();
    pushed?;
    writer.finish()
}

/// A chunk of an entry being carried over, by position; an empty chunk ends it.
type Piece = io::Result<(usize, Vec<u8>)>;

/// re7z's thread side: the entries at `positions` read in the old archive's
/// order (which the new one takes them in) and sent in chunks, each ended by an
/// empty one. Stops when nobody receives.
fn feed_7z(archive: &Path, positions: &[usize], sender: &mpsc::SyncSender<Piece>) {
    let mut gone = false;
    let read = crate::archive::read_entries(archive, crate::archive::Kind::SevenZ, positions, &mut |position, contents| {
        let sent = match contents {
            Ok(contents) => loop {
                let mut buffer = vec![0; 64 * 1024];
                match contents.read(&mut buffer) {
                    Ok(0) => break sender.send(Ok((position, Vec::new()))),
                    Ok(read) => {
                        buffer.truncate(read);
                        if sender.send(Ok((position, buffer))).is_err() {
                            break Err(mpsc::SendError(Ok((position, Vec::new()))));
                        }
                    }
                    Err(error) => break sender.send(Err(error)),
                }
            },
            Err(error) => sender.send(Err(error)),
        };
        if sent.is_err() {
            gone = true;
            return crate::archive::Next::Stop;
        }
        crate::archive::Next::Go
    });
    if let Err(error) = read
        && !gone
    {
        let _ = sender.send(Err(error));
    }
}

/// Where re7z's entries arrive from the reading thread.
pub(super) struct Feed {
    receiver: mpsc::Receiver<Piece>,
    /// The chunk being read, and the position in it.
    chunk: RefCell<(Vec<u8>, usize)>,
}

/// One old 7z entry as the new stream reads it: exactly its old length, counted
/// onto the bar.
pub(super) struct Fed<'s, 'r, 'p> {
    feed: &'s Feed,
    position: usize,
    left: u64,
    report: &'s Shared<'r, 'p>,
    cancelled: &'s Cell<bool>,
}

impl Read for Fed<'_, '_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 || buf.is_empty() {
            return Ok(0);
        }
        let mut chunk = self.feed.chunk.borrow_mut();
        if chunk.1 >= chunk.0.len() {
            let (position, piece) = match self.feed.receiver.recv() {
                Ok(piece) => piece?,
                Err(_) => return Err(Error::new(ErrorKind::UnexpectedEof, t!("The archive ends before it"))),
            };
            if position != self.position || piece.is_empty() {
                return Err(Error::new(ErrorKind::InvalidData, t!("The archive ends before it")));
            }
            *chunk = (piece, 0);
        }
        let (piece, at) = &mut *chunk;
        let room = buf.len().min(piece.len() - *at).min(usize::try_from(self.left).unwrap_or(usize::MAX));
        buf[..room].copy_from_slice(&piece[*at..*at + room]);
        *at += room;
        self.left -= room as u64;
        // The empty chunk that ends it, taken now so the next entry starts on
        // its own first chunk.
        if self.left == 0 && *at >= piece.len() {
            match self.feed.receiver.recv() {
                Ok(Ok((position, end))) if position == self.position && end.is_empty() => {}
                Ok(Err(error)) => return Err(error),
                _ => return Err(Error::new(ErrorKind::InvalidData, t!("The archive ends before it"))),
            }
        }
        drop(chunk);
        advance(self.report, self.cancelled, room as u64)?;
        Ok(room)
    }
}

#[cfg(test)]
mod tests;
