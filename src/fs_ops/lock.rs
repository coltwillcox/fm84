//! Alt+L, the floppy lock: encrypt the selection with a password in the age
//! format - safe to share or carry on a stick - or unlock a locked file. A job
//! like a pack, with a bar and Esc, each file written beside its target and
//! moved into place once complete.
//!
//! age holds one stream, so a directory is locked as a tar and unlocks to that
//! tar, which Enter opens like any archive. The files are those of `age -p` and
//! rage: each opens what the others make.

use super::pack::{Counted, PackPlan, Shared, append_tar};
use super::transfer::place;
use super::*;
use age::secrecy::SecretString;
use std::cell::{Cell, RefCell};

/// A locked file's name ending.
pub const LOCKED_ENDING: &str = ".age";

/// A locked directory's name ending: tar, then age.
const LOCKED_DIR_ENDING: &str = ".tar.age";

/// The scrypt work factor under test, as log2 of its cost: small, where age's
/// own takes a second.
const TEST_WORK_FACTOR: u8 = 4;

/// Whether `path` is named as a locked file - the ending, any case. Only the
/// name: the contents are not checked until unlocking.
pub fn is_locked(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.to_string_lossy().to_ascii_lowercase().ends_with(LOCKED_ENDING) && name.len() > LOCKED_ENDING.len())
}

/// The name `source` locks to: a file's plus `.age`, a directory's plus
/// `.tar.age`.
pub fn locked_name(source: &Path, is_dir: bool) -> OsString {
    let mut name = source.file_name().unwrap_or_default().to_os_string();
    name.push(if is_dir { LOCKED_DIR_ENDING } else { LOCKED_ENDING });
    name
}

/// The name a locked file unlocks to: its own bytes without `.age`. None
/// if it is not locked, or nothing comes before the ending.
pub fn unlocked_name(source: &Path) -> Option<OsString> {
    // The stem: `notes.txt` of `notes.txt.age`.
    is_locked(source).then(|| source.file_stem().map(OsString::from)).flatten()
}

/// What to lock: a file and its length, or a directory walked for its tar.
pub enum LockPlan {
    File { path: PathBuf, len: u64 },
    Dir(PackPlan),
}

impl LockPlan {
    /// The bytes read to lock it, for the bar.
    pub fn bytes(&self) -> u64 {
        match self {
            LockPlan::File { len, .. } => *len,
            LockPlan::Dir(plan) => plan.bytes,
        }
    }
}

/// Plan a lock into `dest`: a file's length, or a directory's tree. None when
/// the walk was stopped.
pub fn plan_lock(source: &Path, is_dir: bool, dest: &Path, report: Report<'_>) -> Result<Option<LockPlan>, Error> {
    if is_dir {
        return Ok(plan_pack(&[(source.to_path_buf(), true)], dest, PackFormat::Tar, None, report)?.map(LockPlan::Dir));
    }
    let len = fs::metadata(source)?.len();
    Ok(Some(LockPlan::File { path: source.to_path_buf(), len }))
}

/// Lock `plan` into `dest` with `password`. Written beside `dest` and moved
/// into place once complete; an existing file is overwritten only when
/// `replacing`.
pub fn lock(plan: &LockPlan, dest: &Path, password: &str, replacing: bool, report: Report<'_>) -> Result<Transfer, Error> {
    let (temp, file) = temp_beside(dest)?;
    let cancelled = Cell::new(false);
    let report = RefCell::new(report);
    let written = write_locked(file, plan, password, &report, &cancelled);
    finish_written(written, &temp, dest, replacing, &cancelled)
}

fn write_locked(file: File, plan: &LockPlan, password: &str, report: &Shared<'_, '_>, cancelled: &Cell<bool>) -> Result<File, Error> {
    let mut recipient = age::scrypt::Recipient::new(SecretString::from(password.to_owned()));
    // age's own factor, tuned to take about a second, is what stops a short
    // password being guessed - and would cost a second per lock in tests.
    if cfg!(test) {
        recipient.set_work_factor(TEST_WORK_FACTOR);
    }
    let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient)).map_err(Error::other)?;
    let mut out = encryptor.wrap_output(io::BufWriter::new(file))?;
    match plan {
        LockPlan::File { path, len } => {
            if !report.borrow_mut().step(Step::Starting(path)) {
                cancelled.set(true);
                return Err(Error::other("Cancelled"));
            }
            let source = File::open(path)?;
            io::copy(&mut Counted::new(source, *len, report, cancelled), &mut out)?;
        }
        LockPlan::Dir(plan) => {
            let mut tar = tar::Builder::new(out);
            tar.follow_symlinks(false);
            append_tar(&mut tar, &plan.members, report, cancelled)?;
            out = tar.into_inner()?;
        }
    }
    out.finish()?.into_inner().map_err(io::IntoInnerError::into_error)
}

/// Unlock `source`, `len` bytes long, into `dest` with `password`. A wrong
/// password, or a file locked to a key instead of a password, is detected
/// before anything is written.
pub fn unlock(source: &Path, len: u64, dest: &Path, password: &str, replacing: bool, report: Report<'_>) -> Result<Transfer, Error> {
    if !report.step(Step::Starting(source)) {
        return Ok(Transfer::Cancelled);
    }
    let cancelled = Cell::new(false);
    let report = RefCell::new(report);
    let counted = Counted::new(File::open(source)?, len, &report, &cancelled);
    let decryptor = age::Decryptor::new_buffered(io::BufReader::new(counted)).map_err(|error| unlock_error(error, &cancelled))?;
    if !decryptor.is_scrypt() {
        return Err(Error::new(ErrorKind::InvalidData, t!("Locked to a key, not a password")));
    }
    let identity = age::scrypt::Identity::new(SecretString::from(password.to_owned()));
    let mut plain = decryptor.decrypt(std::iter::once(&identity as &dyn age::Identity)).map_err(|error| unlock_error(error, &cancelled))?;
    let (temp, file) = temp_beside(dest)?;
    let mut out = io::BufWriter::new(file);
    let written = io::copy(&mut plain, &mut out).and_then(|_| out.into_inner().map_err(io::IntoInnerError::into_error));
    finish_written(written, &temp, dest, replacing, &cancelled)
}

/// A wrong password, told apart from an unreadable file, which is also
/// denied: only another password fixes it.
#[derive(Debug)]
struct WrongPassword;

impl std::fmt::Display for WrongPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t!("Wrong password"))
    }
}

impl std::error::Error for WrongPassword {}

/// Whether `error` is a wrong password.
pub fn is_wrong_password(error: &Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<WrongPassword>())
}

/// An unlock error, in plain words.
fn unlock_error(error: age::DecryptError, cancelled: &Cell<bool>) -> Error {
    use age::DecryptError;
    match error {
        DecryptError::Io(error) => error,
        _ if cancelled.get() => Error::other("Cancelled"),
        DecryptError::DecryptionFailed | DecryptError::KeyDecryptionFailed | DecryptError::NoMatchingKeys | DecryptError::InvalidMac => Error::new(ErrorKind::PermissionDenied, WrongPassword),
        DecryptError::InvalidHeader | DecryptError::UnknownFormat => Error::new(ErrorKind::InvalidData, t!("Not a file locked with age")),
        other => Error::new(ErrorKind::InvalidData, other.to_string()),
    }
}

/// The file written to `temp`, synced and moved to `dest`; or, if only partly
/// written, removed again - a stop reported as one, anything else as its error.
fn finish_written(written: Result<File, Error>, temp: &Path, dest: &Path, replacing: bool, cancelled: &Cell<bool>) -> Result<Transfer, Error> {
    match written.and_then(|file| file.sync_all()) {
        Ok(()) => {
            place(temp, dest, replacing)?;
            crate::archive::forget_index(dest);
            Ok(Transfer::Done)
        }
        Err(error) => {
            let _ = remove_file(temp);
            if cancelled.get() { Ok(Transfer::Cancelled) } else { Err(error) }
        }
    }
}

#[cfg(test)]
mod tests;
