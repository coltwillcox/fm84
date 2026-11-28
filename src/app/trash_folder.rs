//! Alt+T: the system trash in a panel, entered like an archive or git commit.
//! F3 views and F5 copies out; F6 (or Enter on a file) restores, and F8
//! empties for good. A trashed directory's contents can be viewed and copied,
//! but only whole trashed items are restored or emptied.

use super::*;
use std::ffi::OsString;

impl AppState {
    /// Whether a panel is in the trash, at its top or deeper.
    pub fn panel_in_trash(&self, side: Side) -> bool {
        self.panel_archive(side).is_some_and(|archive| crate::archive::trash::is_trash_folder(archive))
    }

    /// Alt+T: the trash in the active panel, or, already there, back to where
    /// the panel was.
    pub fn toggle_trash(&mut self) {
        let side = self.active_side;
        if self.panel_in_trash(side) {
            return self.travel(true);
        }
        match crate::archive::trash::trash_folder() {
            Some(folder) => {
                self.open_dir(side, folder, None);
            }
            None => self.display_error(t!("No home directory to find the trash from").to_string()),
        }
    }

    /// For `items` chosen in the trash, each one's trash id and original path -
    /// or, if one is inside a trashed item, why none can be used.
    fn trashed(&self, items: &[(PathBuf, bool)]) -> Result<Vec<(PathBuf, OsString)>, String> {
        let archive = self.panel_archive(self.active_side).cloned().unwrap_or_default();
        let index = crate::archive::index(&archive).map_err(|error| error.to_string())?;
        let listed = crate::archive::trash::list().map_err(|error| error.to_string())?;
        items
            .iter()
            .map(|(path, _)| {
                let name = path.strip_prefix(&archive).ok().filter(|inner| inner.components().count() == 1);
                let id = name.and_then(|name| index.trash_id(name)).ok_or_else(|| t!("Only what went to the trash whole can be put back or emptied").to_string())?;
                let original = listed.iter().find(|item| item.id == id).map_or_else(|| path.clone(), |item| item.original.join(&item.name));
                Ok((original, id.to_os_string()))
            })
            .collect()
    }

    /// F6, or Enter on a file: restore `items` from the trash. One whose
    /// place has been taken is asked about.
    pub fn restore_from_trash(&mut self, items: Vec<(PathBuf, bool)>) {
        if !crate::archive::trash::can_put_back() {
            return self.display_error(crate::archive::trash::cannot_put_back().to_string());
        }
        match self.trashed(&items) {
            Ok(found) => self.start_job(TransferKind::Restore, Clashes::Ask, move |progress| run_trash_ops(found, crate::archive::trash::restore, progress)),
            Err(message) => self.display_error(message),
        }
    }

    /// F8, after asking: delete `items` from the trash for good.
    pub fn purge_from_trash(&mut self, items: Vec<(PathBuf, bool)>) {
        match self.trashed(&items) {
            Ok(found) => self.start_job(TransferKind::Delete, Clashes::Ask, move |progress| run_trash_ops(found, crate::archive::trash::purge, progress)),
            Err(message) => self.display_error(message),
        }
    }
}

/// The worker behind restoring or emptying: `op` on each item, counted in
/// items, with failures asked about by original path.
fn run_trash_ops(items: Vec<(PathBuf, OsString)>, op: fn(&std::ffi::OsStr) -> std::io::Result<()>, mut progress: JobProgress<'_>) {
    let _ = progress.updates.send(JobUpdate::Total(items.len() as u64));
    for (original, id) in items {
        if !progress.step(Step::Starting(&original)) {
            return progress.finish(Ok(Transfer::Cancelled));
        }
        loop {
            match op(&id) {
                Ok(()) => {
                    progress.step(Step::Advanced(1));
                    break;
                }
                Err(error) => match progress.failed(&original, &error) {
                    crate::fs_ops::Reply::Retry => {}
                    crate::fs_ops::Reply::Skip | crate::fs_ops::Reply::Delete => break,
                    crate::fs_ops::Reply::Abort => return progress.finish(Err(error)),
                },
            }
        }
    }
    progress.finish(Ok(Transfer::Done));
}
