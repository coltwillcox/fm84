//! F12 and the detail lines: the entry under the cursor, read in the
//! background.

use super::*;

/// What the preview shows, read on the preview thread: a file's head, or a
/// directory's entry count.
pub(super) fn read_preview(path: &Path, is_dir: bool) -> Preview {
    if path.symlink_metadata().is_err()
        && let Some(preview) = read_archive_preview(path)
    {
        return preview;
    }
    if !is_dir {
        return crate::viewer::load_preview(path, crate::constants::PREVIEW_MAX_BYTES, crate::constants::PREVIEW_MAX_LINES);
    }
    Preview::Lines(vec![match std::fs::read_dir(path) {
        Ok(entries) => format!("{} items", entries.count()),
        Err(e) => e.to_string(),
    }])
}

/// The preview of an entry inside an archive: a file's head, or a directory's
/// contents. None for a path not in one.
fn read_archive_preview(path: &Path) -> Option<Preview> {
    use crate::archive::{EntryKind, Next};
    let (index, at) = crate::archive::entry_at(path)?;
    let entry = index.entry(at);
    if entry.kind == EntryKind::Dir {
        return Some(Preview::Lines(vec![format!("{} items", index.children(&entry.path).count())]));
    }
    let (EntryKind::File, Some(position)) = (entry.kind, entry.position) else {
        return Some(Preview::Lines(vec![t!("Not a regular file").to_string()]));
    };
    let located = crate::archive::locate(path)?;
    let mut head = None;
    let _ = crate::archive::read_entries(&located.archive, index.kind, &[position], &mut |_, contents| {
        let mut buffer = Vec::new();
        if let Ok(reader) = contents
            && std::io::Read::read_to_end(&mut std::io::Read::take(reader, crate::constants::PREVIEW_MAX_BYTES), &mut buffer).is_ok()
        {
            head = Some(buffer);
        }
        Next::Go
    });
    Some(match head {
        Some(head) => crate::viewer::preview_of(head, crate::constants::PREVIEW_MAX_LINES),
        None => crate::viewer::unreadable_preview(),
    })
}

/// The two lines under the panels about the entry under the cursor. Cached
/// instead of computed while drawing, since gathering stats the file, and a
/// stat on a dead mount would stall the frame.
pub struct CursorDetail {
    /// What it describes, so it is regathered only when the cursor moves.
    pub path: Option<PathBuf>,
    pub name: String,
    pub size: String,
    pub modified: String,
    pub owner: String,
    pub attributes: String,
    pub link: Option<String>,
    /// The address a download came from, shown when F11 asks for it.
    pub origin: Option<String>,
    /// Requested, not yet in: only the name is known.
    pub(super) awaiting: bool,
}

/// What the opposite panel shows in preview mode.
pub struct PreviewState {
    /// None for the parent entry, which shows nothing but keeps the pane, so it
    /// does not flicker back to a table as the cursor passes.
    pub path: Option<PathBuf>,
    pub label: String,
    pub lines: Vec<String>,
    /// A binary file's head, laid out as a hexdump by the renderer. Empty
    /// otherwise, as text comes as lines.
    pub bytes: Vec<u8>,
    /// Requested, not yet in: only the name is shown.
    pub(super) awaiting: bool,
}

impl AppState {
    /// Full path of the entry under the cursor, unless it is the parent entry.
    pub(super) fn cursor_target(&self) -> Option<(PathBuf, String, bool)> {
        let panel = self.panel(self.active_side);
        let (children, state, dir) = (&panel.children, &panel.state, &panel.dir);
        let item = children.get(state.selected()?)?;
        if item.is_parent() {
            return None;
        }
        Some((item.path_in(dir), item.name_full.clone(), item.is_dir))
    }

    /// Gather the detail lines when the cursor moves to something new. Done on
    /// a thread, since it stats the file, reads a link and looks up the owner,
    /// any of which can hang on a dead mount. The name shows at once; the rest
    /// follows, instantly on a responsive disk.
    pub fn refresh_cursor_detail(&mut self) {
        let target = self.cursor_target();
        let path = target.as_ref().map(|(path, _, _)| path.clone());
        let mut wait = Duration::ZERO;
        if self.cursor_detail.as_ref().is_none_or(|detail| detail.path != path) {
            let (name, awaiting) = match target {
                Some((path, name, is_dir)) => {
                    self.workers.detail_worker.ask((path, is_dir, self.options.download_origin));
                    wait = self.workers.detail_wait;
                    (name, true)
                }
                None => (String::new(), false),
            };
            self.cursor_detail = Some(CursorDetail {
                path,
                name,
                size: String::new(),
                modified: String::new(),
                owner: String::new(),
                attributes: String::new(),
                link: None,
                origin: None,
                awaiting,
            });
        }

        if !self.cursor_detail.as_ref().is_some_and(|detail| detail.awaiting) {
            return;
        }
        let Some(((path, _, origin), described)) = self.workers.detail_worker.answer(wait) else {
            return;
        };
        let date_format = self.options.date_format;
        // An answer to the same path asked before F11's download origin was
        // turned on lacks it; the one asked since is still to come.
        let wanted = self.options.download_origin;
        let Some(detail) = self.cursor_detail.as_mut().filter(|detail| detail.path.as_ref() == Some(&path) && origin == wanted) else {
            return;
        };
        detail.awaiting = false;
        // The exact count, since the column rounds it to something like "9 MiB"
        // and the difference is the point.
        detail.size = described.as_ref().and_then(|described| described.size_bytes).map(|bytes| format!("{} bytes", crate::utils::grouped(bytes))).unwrap_or_default();
        // To the second, which the column has no room for either.
        detail.modified = described.as_ref().and_then(|described| described.modified).map(|at| crate::utils::format_exact(at, date_format)).unwrap_or_default();
        detail.owner = described.as_ref().map(|described| described.owner.clone()).unwrap_or_default();
        detail.attributes = described.as_ref().map(|described| described.attributes.clone()).unwrap_or_default();
        detail.origin = described.as_ref().and_then(|described| described.origin.clone());
        detail.link = described.and_then(|described| described.link);
    }

    /// Keep the preview on whatever the cursor is on. Reads only when the
    /// target changes, so holding an arrow key stays cheap - and on a thread,
    /// like the detail lines, for the same reason.
    pub fn refresh_preview(&mut self) {
        if !self.show_preview {
            self.preview = None;
            return;
        }

        let target = self.cursor_target();
        let path = target.as_ref().map(|(path, _, _)| path.clone());
        let mut wait = Duration::ZERO;
        if self.preview.as_ref().is_none_or(|preview| preview.path != path) {
            let (label, awaiting) = match target {
                Some((path, name, is_dir)) => {
                    self.workers.preview_worker.ask((path, is_dir));
                    wait = self.workers.detail_wait;
                    (name, true)
                }
                None => (String::new(), false),
            };
            self.preview = Some(PreviewState {
                path,
                label,
                lines: Vec::new(),
                bytes: Vec::new(),
                awaiting,
            });
        }

        if !self.preview.as_ref().is_some_and(|preview| preview.awaiting) {
            return;
        }
        let Some(((path, _), content)) = self.workers.preview_worker.answer(wait) else {
            return;
        };
        let Some(preview) = self.preview.as_mut().filter(|preview| preview.path.as_ref() == Some(&path)) else {
            return;
        };
        preview.awaiting = false;
        match content {
            Preview::Lines(lines) => preview.lines = lines,
            Preview::Bytes(bytes) => preview.bytes = bytes,
        }
    }
}
