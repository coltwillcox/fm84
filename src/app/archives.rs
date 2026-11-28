//! A panel inside an archive: what it can do there, and what it refuses.

use super::*;

/// The message for anything that would write into an archive.
pub fn read_only() -> &'static str {
    t!("Archives are read-only")
}

impl AppState {
    /// The archive a panel's directory goes through, as its listing found it.
    pub fn panel_archive(&self, side: Side) -> Option<&PathBuf> {
        self.panel(side).archive.as_ref()
    }

    /// A panel's real directory on disk: the one shown, or in an archive, the
    /// archive's - for what needs a real directory, like a terminal, git or a
    /// shell's cd.
    pub fn panel_real_dir(&self, side: Side) -> PathBuf {
        match self.panel_archive(side) {
            Some(archive) => archive.parent().map_or_else(|| archive.clone(), Path::to_path_buf),
            None => self.panel_dir(side),
        }
    }

    /// Ask for `archive`'s password, then run `then`.
    pub fn ask_password(&mut self, archive: PathBuf, wrong: bool, then: Box<dyn FnOnce(&mut AppState)>) {
        self.dialog = Some(Dialog::Password(Box::new(PasswordAsk { archive, input: TextInput::new(), wrong, then })));
    }

    /// Enter on the password: keep it for the archive while fm84 runs, and run
    /// what was waiting.
    pub fn confirm_password(&mut self) {
        let Some(Dialog::Password(ask)) = self.dialog.take() else {
            return;
        };
        if ask.input.text.is_empty() {
            self.dialog = Some(Dialog::Password(ask));
            return;
        }
        crate::archive::set_password(&ask.archive, &ask.input.text);
        (ask.then)(self);
    }

    /// The panel's archive, for writing into: Err, with the reason shown, if it
    /// cannot be written - a git commit, a `.tar.zst`. Ok(None) on disk.
    pub fn archive_to_write(&mut self, side: Side) -> Result<Option<PathBuf>, ()> {
        let Some(archive) = self.panel_archive(side).cloned() else {
            return Ok(None);
        };
        match crate::fs_ops::writable_format(&archive) {
            Ok(_) => Ok(Some(archive)),
            Err(message) => {
                self.display_error(message);
                Err(())
            }
        }
    }

    /// Refuse, with a message, what would write into the panel's archive. True
    /// if it did.
    pub fn refuse_in_archive(&mut self, side: Side) -> bool {
        let inside = self.panel_archive(side).is_some();
        if inside {
            self.display_error(read_only().to_string());
        }
        inside
    }

    /// A file in the active panel's archive, extracted to its own scratch
    /// directory, then shown in the viewer or handed to the system's opener. A
    /// job with a bar and Esc: from a large .tar.gz it can take a while.
    pub fn open_archive_entry(&mut self, path: &Path, view: bool) {
        self.extract_then(path, |dest| if view { AfterJob::View(dest) } else { AfterJob::Open(dest) });
    }

    /// Extract `path` from the active panel's archive to its own scratch
    /// directory, then do `after` with the result.
    pub(super) fn extract_then(&mut self, path: &Path, after: impl FnOnce(PathBuf) -> AfterJob) {
        let Some(archive) = self.panel_archive(self.active_side).cloned() else {
            return;
        };
        let (Ok(inner), Some(name)) = (path.strip_prefix(&archive), path.file_name()) else {
            return;
        };
        let dest = match crate::archive::scratch_dir() {
            Ok(dir) => dir.join(name),
            Err(e) => {
                self.display_error(t!("Cannot make room to open it: {e}", e));
                return;
            }
        };
        let after = after(dest.clone());
        self.start_extract(archive, vec![(inner.to_path_buf(), dest)], Clashes::ReplaceAll, Some(after));
    }

    /// Shift+F3 on two files, either inside a panel's archive. Archived ones
    /// are extracted to scratch first, one job per archive, then compared under
    /// their panel paths. Two on disk are compared at once.
    pub fn compare_anywhere(&mut self, left: PathBuf, right: PathBuf) {
        let archives: Vec<PathBuf> = [self.left.archive.clone(), self.right.archive.clone()].into_iter().flatten().collect();
        // Each archive with what to extract from it.
        let mut out_of: Vec<(PathBuf, Vec<(PathBuf, PathBuf)>)> = Vec::new();
        let mut files = Vec::new();
        for path in [&left, &right] {
            let Some(archive) = archives.iter().find(|archive| path.starts_with(archive)) else {
                files.push(path.clone());
                continue;
            };
            let (Ok(inner), Some(name)) = (path.strip_prefix(archive), path.file_name()) else {
                return;
            };
            let dest = match crate::archive::scratch_dir() {
                Ok(dir) => dir.join(name),
                Err(e) => return self.display_error(t!("Cannot make room to compare: {e}", e)),
            };
            match out_of.iter_mut().find(|(known, _)| known == archive) {
                Some((_, items)) => items.push((inner.to_path_buf(), dest.clone())),
                None => out_of.push((archive.clone(), vec![(inner.to_path_buf(), dest.clone())])),
            }
            files.push(dest);
        }
        let (Some(right_file), Some(left_file)) = (files.pop(), files.pop()) else {
            return;
        };
        if out_of.is_empty() {
            return self.compare_files(left, right);
        }
        let (archive, items) = out_of.remove(0);
        let after = AfterJob::Compare {
            files: (left_file, right_file),
            shown: (left, right),
            then: out_of.pop(),
        };
        self.start_extract(archive, items, Clashes::ReplaceAll, Some(after));
    }

    /// Compare two files, the diff headed with their known paths.
    pub(super) fn compare_shown(&mut self, files: (PathBuf, PathBuf), shown: (PathBuf, PathBuf)) {
        self.compare_files(files.0, files.1);
        if let Some(state) = self.diff_mut() {
            (state.left_path, state.right_path) = shown;
        }
    }
}
