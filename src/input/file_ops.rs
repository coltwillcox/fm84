//! The dialogs that change files - rename, create, copy, move, link, delete -
//! and Shift+F3, which picks two files to compare.

use super::*;
use crate::app::{LOCK_PASSWORD_ROW, LockForm, LockItem, PACK_LEVEL_ROW, PACK_MOVE_ROW, PACK_NAME_ROW, PACK_ROWS, PACK_SEPARATE_ROW, PackArchive, PackForm, PackHow};
use crate::fs_ops::PackFormat;
use std::ffi::{OsStr, OsString};

/// F2 on the entry under the cursor, typed into in place of its name - or,
/// with a selection, on every name selected at once, by a pattern.
pub(super) fn open_rename(app_state: &mut AppState) {
    if app_state.refuse_in_archive(app_state.active_side) {
        return;
    }
    let selected = &app_state.panel(app_state.active_side).selected;
    if !selected.is_empty() {
        let items = chosen_items(app_state).into_iter().map(|(path, _)| path).collect();
        app_state.open_multi_rename(items);
        return;
    }
    let children = &app_state.panel(app_state.active_side).children;
    let state = &app_state.panel(app_state.active_side).state;
    let Some(item) = state.selected().and_then(|index| children.get(index)) else {
        return;
    };

    // Don't rename the parent entry - ".." resolves to the parent directory itself.
    if item.is_parent() {
        return;
    }

    // Under Ctrl+B, the file's own name: it is renamed where it is.
    let mut input = TextInput::new();
    input.set(item.leaf().to_string());
    app_state.dialog = Some(Dialog::Rename(input));
}

/// One dialog serves both: F7 makes a directory, Shift+F4 an empty file.
pub(super) fn toggle_create(app_state: &mut AppState, is_dir: bool) {
    // The same key closes it again; the other one switches what is being made.
    if matches!(app_state.dialog, Some(Dialog::Create { is_dir: making, .. }) if making == is_dir) {
        app_state.dialog = None;
        return;
    }
    // The tree holds directories, and makes nothing else.
    if !is_dir && app_state.panel(app_state.active_side).tree.is_some() {
        return;
    }
    // Inside an archive, made in it.
    if app_state.archive_to_write(app_state.active_side).is_err() {
        return;
    }
    app_state.dialog = Some(Dialog::Create { is_dir, input: TextInput::new() });
}

pub(super) fn handle_rename(app_state: &mut AppState) {
    let Some(Dialog::Rename(input)) = app_state.dialog.take() else {
        return;
    };
    let parent_path = &app_state.panel(app_state.active_side).dir;
    let children = &app_state.panel(app_state.active_side).children;
    let state = &app_state.panel(app_state.active_side).state;
    let Some(item) = state.selected().and_then(|index| children.get(index)) else {
        return;
    };

    // ".." resolves to the parent directory - never rename through it.
    if item.is_parent() {
        return;
    }

    let new_name = input.text;
    // The field opened on the name as shown, which for a name that is not
    // valid UTF-8 is not the name itself. Left as it was, it would rename
    // the file to its own lossy reading.
    // Nothing to rename to: treat it as a cancel, the way F7 treats an empty
    // name. Composing it would point at the parent directory instead.
    if new_name == item.leaf() || new_name.is_empty() {
        return;
    }
    // A rename stays in its directory; moving is F6.
    if !is_plain_name(&new_name) {
        app_state.display_error(t!("Not a plain file name: {name}", name = new_name));
        return;
    }

    // In the directory the file is in, which under Ctrl+B can be one below.
    let original_path = item.path_in(parent_path);
    let new_path = original_path.with_file_name(&new_name);
    let landing = Path::new(&item.name_os).with_file_name(&new_name);

    // rename() replaces the destination without a word. Equal paths mean the
    // name was left alone, which is a no-op rather than a collision - and so
    // does the same entry under another case, which on a case-insensitive
    // filesystem is how "readme" becomes "README".
    if new_path != original_path && path_exists(&new_path) && !is_same_entry(&original_path, &new_path) {
        app_state.display_error(t!("Already exists: {name}", name = new_name));
        return;
    }

    match rename_path(original_path.clone(), new_path.clone()) {
        Ok(_) => {
            // A directory's size is kept by its path, which just changed.
            if let Some(size) = app_state.dir_sizes.remove(&original_path) {
                app_state.dir_sizes.insert(new_path.clone(), size);
            }
            app_state.journal_renames(&[(original_path.clone(), new_path.clone())]);
            app_state.feed_follow(&[(original_path, new_path)]);
            app_state.reload_panel(app_state.active_side, Some(landing.as_os_str()));
        }
        Err(e) => app_state.display_error(e.to_string()),
    }
}

/// F8 or Delete, to the trash unless F11 says otherwise, and Shift+F8 or
/// Shift+Delete for good. That one always asks first, whatever Confirm delete
/// is set to: there is no getting it back.
pub(super) fn open_delete(app_state: &mut AppState, permanently: bool) {
    let items = chosen_items(app_state);
    if items.is_empty() {
        return;
    }
    // In the trash, emptied for good: always asked.
    if app_state.panel_in_trash(app_state.active_side) {
        app_state.dialog = Some(Dialog::Delete { items, to_trash: false });
        return;
    }
    // Inside an archive there is no trash to go to, and no getting it back:
    // always asked, as Shift+F8 is.
    match app_state.archive_to_write(app_state.active_side) {
        Err(()) => return,
        Ok(Some(_)) => {
            app_state.dialog = Some(Dialog::Delete { items, to_trash: false });
            return;
        }
        Ok(None) => {}
    }
    let to_trash = app_state.options.delete_to_trash && !permanently;
    app_state.dialog = Some(Dialog::Delete { items, to_trash });
    if !app_state.options.confirm_delete && !permanently {
        handle_delete_confirm(app_state);
    }
}

pub(super) fn handle_delete_confirm(app_state: &mut AppState) {
    // The removals, the panel reload and the selections are all handled by the
    // job as it finishes, the same as a copy or a move.
    if let Some(Dialog::Delete { items, to_trash }) = app_state.dialog.take() {
        if app_state.panel_in_trash(app_state.active_side) {
            app_state.purge_from_trash(items);
        } else if let Some(archive) = app_state.panel_archive(app_state.active_side).cloned() {
            let remove = items.iter().filter_map(|(path, _)| path.strip_prefix(&archive).ok()).filter(|inner| !inner.as_os_str().is_empty()).map(Path::to_path_buf).collect();
            app_state.start_repack(archive, crate::fs_ops::Repack { remove, ..Default::default() }, false, Clashes::Ask, None);
        } else if to_trash {
            app_state.start_trash(items);
        } else if app_state.options.burst_delete {
            app_state.explode_then_delete(items);
        } else {
            app_state.start_delete(items);
        }
    }
}

pub(super) fn handle_create_confirm(app_state: &mut AppState) {
    let Some(Dialog::Create { is_dir, input }) = app_state.dialog.take() else {
        return;
    };
    let name = input.text;
    if name.is_empty() {
        return;
    }

    // Made in the directory on show, not in one named by the path typed.
    if !is_plain_name(&name) {
        app_state.display_error(t!("Not a plain file name: {name}", name));
        return;
    }

    // In the tree, made in the directory under its cursor.
    let parent_path = app_state.tree_cursor(app_state.active_side).unwrap_or_else(|| app_state.panel(app_state.active_side).dir.clone());
    let path = parent_path.join(&name);
    if let Some(archive) = app_state.panel_archive(app_state.active_side).cloned() {
        let Ok(inner) = path.strip_prefix(&archive) else {
            return;
        };
        if crate::archive::entry_at(&path).is_some() {
            return app_state.display_error(t!("Already exists: {name}", name));
        }
        let make = vec![(inner.to_path_buf(), is_dir)];
        return app_state.start_repack(archive, crate::fs_ops::Repack { make, ..Default::default() }, false, Clashes::Ask, Some(path));
    }
    if app_state.panel(app_state.active_side).tree.is_some() {
        return match create_directory(path.clone()) {
            Ok(()) => app_state.tree_reveal(path),
            Err(e) => app_state.display_error(e.to_string()),
        };
    }
    let result = if is_dir { create_directory(path) } else { create_file(path) };
    match result {
        Ok(_) => app_state.reload_panel(app_state.active_side, Some(name.as_ref())),
        Err(e) => app_state.display_error(e.to_string()),
    }
}

/// F5 or F6: copy or move what is chosen, to where the dialog is told. For a
/// single file it opens on that file's path in the other panel, ready to be
/// given another name; for anything else - several entries, or a directory -
/// on the other panel's directory. Enter alone does what it always did. With
/// Confirm copy and move off there is no dialog, and it goes straight there.
pub(super) fn open_transfer(app_state: &mut AppState, is_copy: bool) {
    let sources = chosen_items(app_state);
    if sources.is_empty() {
        return;
    }
    // F6 in the trash puts back where it came from.
    if !is_copy && app_state.panel_in_trash(app_state.active_side) {
        return app_state.restore_from_trash(sources);
    }
    // Out of an archive is a copy; a move would take entries out of it.
    if !is_copy && app_state.refuse_in_archive(app_state.active_side) {
        return;
    }
    // Where the other panel is going, should it be on its way somewhere.
    let other = app_state.panel_dir(!app_state.active_side);
    // F5 on the first of a file's pieces joins them, into the file they
    // were cut from - not out of an archive, where they are not on the disk.
    let joined = match &sources[..] {
        [(file, false)] if is_copy && app_state.panel_archive(app_state.active_side).is_none() && crate::fs_ops::pieces_of(file).is_some() => crate::fs_ops::whole_of(file),
        _ => None,
    };
    if !app_state.options.confirm_copy_move {
        match (&sources[..], &joined) {
            ([(file, _)], Some(whole)) => submit_transfer(app_state, vec![(file.clone(), other.join(whole.file_name().unwrap_or_default()), false)], true),
            _ => go_transfer(app_state, &sources, &other, true, is_copy),
        }
        return;
    }
    let (default, into_dir) = match (&sources[..], &joined) {
        (_, Some(whole)) => (other.join(whole.file_name().unwrap_or_default()), false),
        ([(file, false)], None) => (other.join(file.file_name().unwrap_or_default()), false),
        _ => (other, true),
    };
    let join = joined.is_some();
    // A directory gets a separator on the end, which says it is one and
    // leaves the cursor where a name would be typed.
    let mut opened_with = default.to_string_lossy().into_owned();
    if into_dir && !opened_with.ends_with(std::path::is_separator) {
        opened_with.push(std::path::MAIN_SEPARATOR);
    }
    let mut input = TextInput::new();
    input.set(opened_with.clone());
    app_state.dialog = Some(Dialog::Transfer {
        sources,
        is_copy,
        input,
        opened_with,
        default,
        join,
    });
}

/// Enter on the copy or move dialog.
pub(super) fn handle_transfer_confirm(app_state: &mut AppState) {
    let Some(Dialog::Transfer {
        sources, is_copy, input, opened_with, default, ..
    }) = app_state.dialog.take()
    else {
        return;
    };
    // As it opened: the file to exactly that path - so one in the way is
    // asked about, or refused if it is a directory, as F5 always did - and
    // anything else into that directory.
    if input.text == opened_with {
        match &sources[..] {
            [(file, false)] if !opened_with.ends_with(std::path::is_separator) => submit_transfer(app_state, vec![(file.clone(), default, false)], is_copy),
            _ => go_transfer(app_state, &sources, &default, true, is_copy),
        }
        return;
    }
    // Nothing to copy to: taken as a cancel, as an empty name is by F2 and F7.
    if input.text.trim().is_empty() {
        return;
    }
    let base = &app_state.panel(app_state.active_side).dir;
    let destination = typed_path(&input.text, base);
    go_transfer(app_state, &sources, &destination, input.text.ends_with(std::path::is_separator), is_copy);
}

/// Copy or move `sources` to `destination`, read as transfer_targets reads it.
fn go_transfer(app_state: &mut AppState, sources: &[(PathBuf, bool)], destination: &Path, names_dir: bool, is_copy: bool) {
    // Into an archive: the other panel inside one, or a path typed through
    // one. Asked of the disk, as transfer_targets asks it.
    if let Some(located) = crate::archive::locate(destination) {
        return into_archive(app_state, sources, located, names_dir, is_copy);
    }
    match transfer_targets(sources, destination, names_dir) {
        Ok(items) => submit_transfer(app_state, items, is_copy),
        Err(message) => app_state.display_error(message),
    }
}

/// Start a confirmed copy or move. Every destination is checked before
/// anything is written, for what no answer could make safe - an item onto
/// itself, a directory into itself, a file and a directory in each other's
/// place - since bailing out partway would leave some items done and the rest
/// not. Files already there go by F11's "When destination exists": asked
/// about one at a time as the job reaches them, written over, or - for Refuse
/// - the whole job refused before it starts.
fn submit_transfer(app_state: &mut AppState, items: Vec<(PathBuf, PathBuf, bool)>, is_copy: bool) {
    // Into an archive, whichever way the destination was arrived at: a
    // single file to a name there, as F5 opens on. Not one onto an archive
    // of the same name, which is a file like any other to write over.
    if let [(source, dest, is_dir)] = &items[..]
        && let Some(located) = crate::archive::locate(dest)
        && !located.inner.as_os_str().is_empty()
    {
        let sources = [(source.clone(), *is_dir)];
        return into_archive(app_state, &sources, located, false, is_copy);
    }
    if items.iter().any(|(_, dest, _)| dest.parent().is_some_and(|dir| crate::archive::locate(dir).is_some())) {
        return app_state.display_error(read_only().to_string());
    }
    if let Some(archive) = app_state.panel_archive(app_state.active_side).cloned() {
        return submit_extract(app_state, archive, items);
    }
    let taken = match check_destinations(&items) {
        Ok(taken) => taken,
        Err(message) => {
            app_state.display_error(message);
            return;
        }
    };
    // The work itself, the panel reload and the selections are all handled
    // by the job as it finishes.
    match app_state.options.on_existing {
        OnExisting::Refuse if !taken.is_empty() => app_state.display_error(t!("Destination already exists: {path}", path = taken[0].display())),
        OnExisting::Overwrite => app_state.start_transfer(items, is_copy, Clashes::ReplaceAll),
        OnExisting::KeepBoth => app_state.start_transfer(items, is_copy, Clashes::KeepBothAll),
        OnExisting::Ask | OnExisting::Refuse => app_state.start_transfer(items, is_copy, Clashes::Ask),
    }
}

/// F5 or F6 into an archive: each source into the directory the path
/// names there under its own name, or a single file to a name of its own.
/// What no answer could make safe is refused before anything is written -
/// the archive into itself, a file and a directory in each other's place -
/// and names it already has go by F11's "When destination exists", asked
/// about one at a time as the job reaches them. Moved, what went in is
/// taken off the disk once the archive is written.
fn into_archive(app_state: &mut AppState, sources: &[(PathBuf, bool)], located: crate::archive::Located, names_dir: bool, is_copy: bool) {
    use crate::archive::EntryKind;
    if app_state.panel_archive(app_state.active_side).is_some() {
        return app_state.display_error(t!("Copy it out of the archive first: what goes into an archive has to be on the disk").to_string());
    }
    let crate::archive::Located { archive, inner } = located;
    if let Err(message) = crate::fs_ops::writable_format(&archive) {
        return app_state.display_error(message);
    }
    let index = match crate::archive::index(&archive) {
        Ok(index) => index,
        // Its names locked: its password, and in once it is given.
        Err(error) if crate::archive::locked(&error).is_some() => {
            let (sources, wrong) = (sources.to_vec(), crate::archive::locked(&error).is_some_and(|locked| locked.wrong));
            let located = crate::archive::Located { archive: archive.clone(), inner };
            return app_state.ask_password(archive, wrong, Box::new(move |app: &mut AppState| into_archive(app, &sources, located, names_dir, is_copy)));
        }
        Err(error) => return app_state.display_error(error.to_string()),
    };
    let destination = archive.join(&inner);
    let targets: Vec<(PathBuf, PathBuf)> = if index.is_dir(&inner) {
        sources.iter().filter_map(|(source, _)| Some((source.clone(), inner.join(source.file_name()?)))).collect()
    } else if names_dir {
        return app_state.display_error(t!("No such directory: {path}", path = destination.display()));
    } else if let [(source, _)] = sources {
        match inner.parent() {
            Some(parent) if index.is_dir(parent) => vec![(source.clone(), inner.clone())],
            _ => return app_state.display_error(t!("No such directory: {path}", path = destination.parent().unwrap_or(&destination).display())),
        }
    } else {
        return app_state.display_error(t!("{count} items need a directory to go into, and {path} is not one", count = sources.len(), path = destination.display()));
    };
    let mut taken = Vec::new();
    for (source, name) in &targets {
        if archive.starts_with(source) {
            return app_state.display_error(t!("Cannot copy \"{path}\" into itself", path = source.display()));
        }
        let Some(at) = index.find(name) else {
            continue;
        };
        let dest = archive.join(name);
        let coming_dir = source.symlink_metadata().is_ok_and(|metadata| metadata.is_dir());
        match (coming_dir, index.entry(at).kind == EntryKind::Dir) {
            (false, true) => return app_state.display_error(t!("Cannot replace directory {path} with a file", path = dest.display())),
            (true, false) => return app_state.display_error(t!("Cannot replace file {path} with a directory", path = dest.display())),
            _ => taken.push(dest),
        }
    }
    let edits = crate::fs_ops::Repack { add: targets, ..Default::default() };
    let clashes = match app_state.options.on_existing {
        OnExisting::Refuse if !taken.is_empty() => return app_state.display_error(t!("Destination already exists: {path}", path = taken[0].display())),
        OnExisting::Overwrite => Clashes::ReplaceAll,
        OnExisting::KeepBoth => Clashes::KeepBothAll,
        OnExisting::Ask | OnExisting::Refuse => Clashes::Ask,
    };
    app_state.start_repack(archive, edits, !is_copy, clashes, None);
}

/// F5 from a panel inside an archive: copy the entries out. What no answer
/// could make safe is refused before anything is written, as for a copy - a
/// file and a directory in each other's place - going by what the archive
/// says each entry is, since none of them is on the disk to be asked.
fn submit_extract(app_state: &mut AppState, archive: PathBuf, items: Vec<(PathBuf, PathBuf, bool)>) {
    let mut taken = Vec::new();
    let mut extracting = Vec::new();
    for (source, dest, is_dir) in items {
        if let Ok(metadata) = dest.symlink_metadata() {
            match (is_dir, metadata.is_dir()) {
                (false, true) => return app_state.display_error(t!("Cannot replace directory {path} with a file", path = dest.display())),
                (true, false) => return app_state.display_error(t!("Cannot replace file {path} with a directory", path = dest.display())),
                _ => taken.push(dest.clone()),
            }
        }
        let Ok(inner) = source.strip_prefix(&archive) else {
            continue;
        };
        extracting.push((inner.to_path_buf(), dest));
    }
    match app_state.options.on_existing {
        OnExisting::Refuse if !taken.is_empty() => app_state.display_error(t!("Destination already exists: {path}", path = taken[0].display())),
        OnExisting::Overwrite => app_state.start_extract(archive, extracting, Clashes::ReplaceAll, None),
        OnExisting::KeepBoth => app_state.start_extract(archive, extracting, Clashes::KeepBothAll, None),
        OnExisting::Ask | OnExisting::Refuse => app_state.start_extract(archive, extracting, Clashes::Ask, None),
    }
}

/// Alt+F9: the whole of an archive - the one under the cursor, or the one
/// the panel is inside - extracted to where the dialog is told, opening on
/// the other panel's directory. Without the dialog, when F11 turns off
/// confirming copies, straight there.
pub(super) fn open_extract_all(app_state: &mut AppState) {
    let side = app_state.active_side;
    let archive = match app_state.panel_archive(side) {
        Some(archive) => archive.clone(),
        None => {
            let panel = app_state.panel(side);
            let (children, state, dir) = (&panel.children, &panel.state, &panel.dir);
            let item = state.selected().and_then(|index| children.get(index));
            match item.map(|item| item.path_in(dir)).filter(|path| item.is_some_and(|item| !item.is_dir) && crate::archive::kind_of(path).is_some()) {
                Some(path) => path,
                None => return app_state.display_error(t!("Put the cursor on an archive to extract it").to_string()),
            }
        }
    };
    let other = app_state.panel_dir(!side);
    if !app_state.options.confirm_copy_move {
        return go_extract_all(app_state, archive, &other);
    }
    let mut text = other.to_string_lossy().into_owned();
    if !text.ends_with(std::path::is_separator) {
        text.push(std::path::MAIN_SEPARATOR);
    }
    let mut input = TextInput::new();
    input.set(text.clone());
    app_state.dialog = Some(Dialog::Extract {
        archive,
        input,
        default: other,
        opened_with: text,
    });
}

/// Enter on the extract dialog. A path that is not absolute is from the
/// directory the panel is in - for one inside an archive, the directory the
/// archive is in.
pub(super) fn handle_extract_confirm(app_state: &mut AppState) {
    let Some(Dialog::Extract { archive, input, default, opened_with }) = app_state.dialog.take() else {
        return;
    };
    if input.text.trim().is_empty() {
        return;
    }
    let destination = if input.text == opened_with { default } else { typed_path(&input.text, &app_state.panel_real_dir(app_state.active_side)) };
    go_extract_all(app_state, archive, &destination);
}

/// Everything in `archive`, into `destination`, which has to be there. Each
/// file in the way is asked about as the job reaches it, or written over as
/// F11 says: the archive is not read here, so nothing can be checked ahead.
fn go_extract_all(app_state: &mut AppState, archive: PathBuf, destination: &Path) {
    if crate::archive::locate(destination).is_some() {
        return app_state.display_error(read_only().to_string());
    }
    if !destination.is_dir() {
        return app_state.display_error(t!("No such directory: {path}", path = destination.display()));
    }
    let clashes = match app_state.options.on_existing {
        OnExisting::Overwrite => Clashes::ReplaceAll,
        OnExisting::KeepBoth => Clashes::KeepBothAll,
        OnExisting::Ask | OnExisting::Refuse => Clashes::Ask,
    };
    app_state.start_extract(archive, vec![(PathBuf::new(), destination.to_path_buf())], clashes, None);
}

/// Alt+P: pack what is chosen into an archive, asking where - opening on the
/// other panel's directory with a name from what is packed: a file's without
/// its ending, a directory's, or for several the name of the directory they
/// are in. A zip unless Tab says otherwise, as hard as last time.
pub(super) fn open_pack(app_state: &mut AppState) {
    let side = app_state.active_side;
    if app_state.panel_archive(side).is_some() {
        return app_state.display_error(t!("Copy it out of the archive first: what is packed has to be on the disk").to_string());
    }
    let sources = chosen_items(app_state);
    if sources.is_empty() {
        return;
    }
    let base = pack_base(&sources, &app_state.panel_dir(side));
    let dir = app_state.panel_dir(!side);
    let dir_shown = dir.to_string_lossy().into_owned();
    let mut input = TextInput::new();
    input.set(dir.join(with_ending(&base, PackFormat::Zip.extension())).to_string_lossy().into_owned());
    let mut leave_out = TextInput::new();
    leave_out.set(app_state.recall.pack_leave_out.clone());
    app_state.dialog = Some(Dialog::Pack(Box::new(PackForm {
        sources,
        input,
        base,
        dir,
        dir_shown,
        focus: PACK_NAME_ROW,
        level: app_state.recall.pack_level,
        separate: false,
        move_after: false,
        leave_out,
        password: TextInput::new(),
        again: TextInput::new(),
    })));
}

/// The name an archive of `sources` is given, before its ending: a file's
/// without its ending, a directory's, or for several the name of `dir`, the
/// one they are in. Its bytes as they are, a name that is not UTF-8 included.
fn pack_base(sources: &[(PathBuf, bool)], dir: &Path) -> OsString {
    let base = match sources {
        [(path, true)] => path.file_name(),
        [(path, false)] => path.file_stem(),
        _ => dir.file_name(),
    };
    base.map_or_else(|| OsString::from("archive"), OsString::from)
}

/// `base` with `ending` on the end.
fn with_ending(base: &OsStr, ending: &str) -> OsString {
    let mut name = base.to_os_string();
    name.push(ending);
    name
}

/// The name typed for the archive, as the filesystem is to have it: while
/// it starts with `base` as the field showed it, a name that is not UTF-8,
/// with `base`'s own bytes there.
fn typed_name(name: &str, base: &OsStr) -> OsString {
    match name.strip_prefix(&*base.to_string_lossy()) {
        Some(rest) if base.to_str().is_none() => with_ending(base, rest),
        _ => OsString::from(name),
    }
}

/// Tab on the pack dialog: the next format, by the ending of the name.
pub(super) fn cycle_pack_format(app_state: &mut AppState) {
    let Some(Dialog::Pack(form)) = &mut app_state.dialog else {
        return;
    };
    form.input.set(next_pack_format(&form.input.text));
}

/// Up or Down on the pack dialog: the row before or after, going round.
pub(super) fn move_pack_focus(app_state: &mut AppState, forward: bool) {
    let Some(Dialog::Pack(form)) = &mut app_state.dialog else {
        return;
    };
    form.focus = if forward { (form.focus + 1) % PACK_ROWS } else { (form.focus + PACK_ROWS - 1) % PACK_ROWS };
}

/// Space, Left or Right on one of the pack dialog's options: the level the
/// way the arrow points, or the switch turned over. One for each puts
/// `*` in place of the name, which each is then named in place of, and
/// takes it back to the name when it is turned off.
pub(super) fn change_pack_option(app_state: &mut AppState, forward: bool) {
    let Some(Dialog::Pack(form)) = &mut app_state.dialog else {
        return;
    };
    match form.focus {
        PACK_LEVEL_ROW => form.level = form.level.step(forward),
        PACK_SEPARATE_ROW => {
            form.separate = !form.separate;
            let typed = PathBuf::from(&form.input.text);
            let ending = PackFormat::of(&typed).unwrap_or(PackFormat::Zip).extension();
            let name = if form.separate { OsString::from(format!("*{ending}")) } else { with_ending(&form.base, ending) };
            form.input.set(typed.parent().unwrap_or(Path::new("")).join(name).to_string_lossy().into_owned());
        }
        PACK_MOVE_ROW => form.move_after = !form.move_after,
        _ => {}
    }
}

/// `name` with the ending of the format after the one it has - longest
/// ending first, so `.tar.gz` is not taken for `.gz` on a `.tar` - or a zip's
/// for one with none.
pub(super) fn next_pack_format(name: &str) -> String {
    // The front of the name with `ending` taken off it, in any case.
    let without = |ending: &str| {
        let at = name.len().checked_sub(ending.len())?;
        (name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(ending)).then(|| &name[..at])
    };
    // Each format's ending, and the short ones that name it as well -
    // `.tgz` is a `.tar.gz` - with where it is in the round.
    let short = [(".tgz", PackFormat::TarGz), (".txz", PackFormat::TarXz), (".tbz2", PackFormat::TarBz2), (".tbz", PackFormat::TarBz2), (".tzst", PackFormat::TarZst)];
    let place = |format: PackFormat| PackFormat::ALL.iter().position(|known| *known == format).expect("every format is in the round");
    let mut known: Vec<(usize, &str)> = PackFormat::ALL.iter().map(|&format| (place(format), format.extension())).chain(short.iter().map(|&(ending, format)| (place(format), ending))).collect();
    known.sort_by_key(|(_, ending)| std::cmp::Reverse(ending.len()));
    match known.into_iter().find_map(|(at, ending)| without(ending).map(|front| (at, front))) {
        Some((at, front)) => format!("{front}{}", PackFormat::ALL[(at + 1) % PackFormat::ALL.len()].extension()),
        None => format!("{name}{}", PackFormat::Zip.extension()),
    }
}

/// Enter on the pack dialog. A name that is not absolute is from the
/// active panel's directory. One for each, the name is only where they go
/// and in what: each archive is named after what is in it, numbered when
/// two would have the same name. What is already there is written over only
/// when F11 says to overwrite: one archive in place of another is not asked
/// about a file at a time, as a copy is.
pub(super) fn handle_pack_confirm(app_state: &mut AppState) {
    let Some(Dialog::Pack(form)) = app_state.dialog.take() else {
        return;
    };
    let PackForm {
        sources,
        input,
        base,
        dir: opened_in,
        dir_shown,
        level,
        separate,
        move_after,
        leave_out,
        password,
        again,
        ..
    } = *form;
    if input.text.trim().is_empty() {
        return;
    }
    // Still in the directory it opened in: there, as the filesystem has it.
    let typed = match input.text.strip_prefix(&dir_shown).and_then(|rest| rest.strip_prefix(std::path::is_separator)) {
        Some(name) if !name.is_empty() && !name.contains(std::path::is_separator) => opened_in.join(typed_name(name, &base)),
        _ => typed_path(&input.text, &app_state.panel_dir(app_state.active_side)),
    };
    let Some(format) = PackFormat::of(&typed) else {
        let endings: Vec<&str> = PackFormat::ALL.iter().map(|format| format.extension()).collect();
        return app_state.display_error(t!("Name it as an archive, ending in {endings}", endings = endings.join(", ")));
    };
    let dir = match typed.parent() {
        Some(dir) if crate::archive::locate(dir).is_some() => return app_state.display_error(read_only().to_string()),
        Some(dir) if dir.is_dir() => dir.to_path_buf(),
        Some(dir) => return app_state.display_error(t!("No such directory: {path}", path = dir.display())),
        None => return app_state.display_error(t!("Cannot pack into {path}", path = typed.display())),
    };
    // A password, typed the same twice, for what can hold one.
    let password = match password.text.as_str() {
        // Typed only the second time, as much a mistake as two that differ.
        "" if !again.text.is_empty() => return app_state.display_error(t!("The two passwords are not the same").to_string()),
        "" => None,
        _ if !matches!(format, PackFormat::Zip | PackFormat::SevenZ) => return app_state.display_error(t!("Only a .zip or a .7z can have a password").to_string()),
        typed if typed != again.text => return app_state.display_error(t!("The two passwords are not the same").to_string()),
        typed => Some(typed.to_string()),
    };
    let leave_out = leave_out.text.trim().to_string();
    app_state.recall.pack_level = level;
    app_state.recall.pack_leave_out.clone_from(&leave_out);
    let wanted: Vec<(Vec<(PathBuf, bool)>, PathBuf)> = if separate {
        sources
            .into_iter()
            .map(|source| {
                let dest = dir.join(with_ending(&pack_base(std::slice::from_ref(&source), &dir), format.extension()));
                (vec![source], dest)
            })
            .collect()
    } else {
        vec![(sources, typed)]
    };
    let mut archives: Vec<PackArchive> = Vec::with_capacity(wanted.len());
    for (sources, dest) in wanted {
        let taken = |candidate: &Path| path_exists(candidate) || archives.iter().any(|archive| archive.dest == candidate);
        let (dest, replacing) = match dest.symlink_metadata() {
            // Two of what is packed with one name: the second numbered.
            _ if archives.iter().any(|archive| archive.dest == dest) => (crate::fs_ops::free_name_among(&dest, taken), false),
            Ok(metadata) if metadata.is_dir() => return app_state.display_error(t!("{path} is a directory", path = dest.display())),
            Ok(_) if app_state.options.on_existing == OnExisting::Overwrite => (dest, true),
            // Beside it, as a copy keeps both.
            Ok(_) if app_state.options.on_existing == OnExisting::KeepBoth => (crate::fs_ops::free_name_among(&dest, taken), false),
            Ok(_) => return app_state.display_error(t!("Already exists: {path} - another name, or Overwrite or Keep both under F11", path = dest.display())),
            Err(_) => (dest, false),
        };
        // Written over, an archive that is one of what goes into it would be
        // packed with nothing: the walk leaves out the archive being made.
        if let Some((source, _)) = sources.iter().find(|(source, _)| is_same_entry(source, &dest)) {
            return app_state.display_error(t!("Cannot pack \"{path}\" into itself", path = source.display()));
        }
        archives.push(PackArchive { sources, dest, replacing });
    }
    // Gone into straight after, it opens with the password it was made with.
    if let Some(password) = &password {
        for archive in &archives {
            crate::archive::set_password(&archive.dest, password);
        }
    }
    let leave_out = (!leave_out.is_empty()).then_some(leave_out);
    app_state.start_pack(archives, PackHow { format, level, move_after, leave_out, password });
}

/// Alt+L: lock what is chosen with a password, or - every one of them a
/// locked file - open it again. What comes of it goes in the other panel's
/// directory, for a stick or a share; the cursor starts on the password.
pub(super) fn open_lock(app_state: &mut AppState) {
    let side = app_state.active_side;
    if app_state.panel_archive(side).is_some() {
        return app_state.display_error(t!("Copy it out of the archive first: what is locked has to be on the disk").to_string());
    }
    let sources = chosen_items(app_state);
    if sources.is_empty() {
        return;
    }
    let unlock = sources.iter().all(|(path, is_dir)| !is_dir && crate::fs_ops::is_locked(path));
    let default = app_state.panel_dir(!side);
    let opened_with = default.to_string_lossy().into_owned();
    let mut input = TextInput::new();
    input.set(opened_with.clone());
    app_state.dialog = Some(Dialog::Lock(Box::new(LockForm {
        sources,
        unlock,
        input,
        default,
        opened_with,
        focus: LOCK_PASSWORD_ROW,
        password: TextInput::new(),
        again: TextInput::new(),
    })));
}

/// Up or Down on Alt+L's dialog: the row before or after, going round.
pub(super) fn move_lock_focus(app_state: &mut AppState, forward: bool) {
    let Some(Dialog::Lock(form)) = &mut app_state.dialog else {
        return;
    };
    let rows = form.rows();
    form.focus = if forward { (form.focus + 1) % rows } else { (form.focus + rows - 1) % rows };
}

/// Enter on Alt+L's dialog. Each is named after what it came from: `.age`
/// on the end of a file locked, `.tar.age` of a directory, and taken off
/// one opened. A name already there is dealt with as Pack does, by F11's
/// When destination exists - a lock is not asked about a file at a time.
pub(super) fn handle_lock_confirm(app_state: &mut AppState) {
    let Some(Dialog::Lock(form)) = app_state.dialog.take() else {
        return;
    };
    let LockForm {
        sources,
        unlock,
        input,
        default,
        opened_with,
        password,
        again,
        ..
    } = *form;
    if password.text.is_empty() {
        return app_state.display_error(t!("Type the password first").to_string());
    }
    if !unlock && password.text != again.text {
        return app_state.display_error(t!("The two passwords are not the same").to_string());
    }
    let dir = if input.text == opened_with { default } else { typed_path(&input.text, &app_state.panel_dir(app_state.active_side)) };
    if crate::archive::locate(&dir).is_some() {
        return app_state.display_error(read_only().to_string());
    }
    if !dir.is_dir() {
        return app_state.display_error(t!("No such directory: {path}", path = dir.display()));
    }
    let mut items: Vec<LockItem> = Vec::with_capacity(sources.len());
    for (source, is_dir) in sources {
        let name = if unlock { crate::fs_ops::unlocked_name(&source) } else { Some(crate::fs_ops::locked_name(&source, is_dir)) };
        let Some(name) = name else {
            continue;
        };
        let dest = dir.join(name);
        let taken = |candidate: &Path| path_exists(candidate) || items.iter().any(|item| item.dest == candidate);
        let (dest, replacing) = match dest.symlink_metadata() {
            // Two with one name - `a` from two directories: the second numbered.
            _ if items.iter().any(|item| item.dest == dest) => (crate::fs_ops::free_name_among(&dest, taken), false),
            Ok(metadata) if metadata.is_dir() => return app_state.display_error(t!("{path} is a directory", path = dest.display())),
            Ok(_) if is_same_entry(&source, &dest) => (crate::fs_ops::free_name_among(&dest, taken), false),
            Ok(_) if app_state.options.on_existing == OnExisting::Overwrite => (dest, true),
            Ok(_) if app_state.options.on_existing == OnExisting::KeepBoth => (crate::fs_ops::free_name_among(&dest, taken), false),
            Ok(_) => return app_state.display_error(t!("Already exists: {path} - another name, or Overwrite or Keep both under F11", path = dest.display())),
            Err(_) => (dest, false),
        };
        items.push(LockItem { source, is_dir, dest, replacing });
    }
    if items.is_empty() {
        return;
    }
    app_state.start_lock(items, password.text, unlock);
}

/// Alt+H: the checksums of what is chosen - SHA-256 to start with - or, on
/// a checksum file alone, the files it names checked against it.
pub(super) fn open_checksums(app_state: &mut AppState) {
    let side = app_state.active_side;
    if app_state.panel_archive(side).is_some() {
        return app_state.display_error(t!("Copy it out of the archive first: checksums are worked out of files on the disk").to_string());
    }
    let sources = chosen_items(app_state);
    if let [(path, false)] = &sources[..]
        && crate::checksum::is_sums_file(path)
    {
        return app_state.start_check(path.clone());
    }
    if !sources.is_empty() {
        let base = app_state.panel_dir(side);
        app_state.start_checksums(sources, base);
    }
}

/// Keys on the checksum report: scrolling, C to copy, Enter to write a
/// checksum file, Tab or Right for the next algorithm and Shift+Tab or Left
/// for the one before - all worked out already, so the list changes in
/// place - and Esc to close.
/// Alt+R's dossier: scrolled through, and put away.
pub(super) fn dossier_key(app_state: &mut AppState, code: KeyCode) {
    let Some(Dialog::Dossier(view)) = &mut app_state.dialog else {
        return;
    };
    match code {
        KeyCode::Up => view.scroll = view.scroll.saturating_sub(1),
        KeyCode::Down => view.scroll = view.scroll.saturating_add(1),
        KeyCode::PageUp => view.scroll = view.scroll.saturating_sub(view.room),
        KeyCode::PageDown => view.scroll = view.scroll.saturating_add(view.room),
        KeyCode::Home => view.scroll = 0,
        // Held to what there is when it is drawn.
        KeyCode::End => view.scroll = usize::MAX,
        KeyCode::Esc | KeyCode::Enter => app_state.dialog = None,
        _ => {}
    }
}

/// Ctrl+E's plan: scrolled through, run, or put away to edit some more.
pub(super) fn dir_edit_key(app_state: &mut AppState, code: KeyCode) {
    let Some(Dialog::DirEdit(plan)) = &mut app_state.dialog else {
        return;
    };
    match code {
        KeyCode::Up => plan.scroll = plan.scroll.saturating_sub(1),
        KeyCode::Down => plan.scroll = plan.scroll.saturating_add(1),
        KeyCode::PageUp => plan.scroll = plan.scroll.saturating_sub(plan.room),
        KeyCode::PageDown => plan.scroll = plan.scroll.saturating_add(plan.room),
        KeyCode::Home => plan.scroll = 0,
        // Held to what there is when it is drawn.
        KeyCode::End => plan.scroll = usize::MAX,
        KeyCode::Enter => app_state.apply_dir_edit(),
        KeyCode::Esc => app_state.dialog = None,
        _ => {}
    }
}

pub(super) fn checksums_key(app_state: &mut AppState, code: KeyCode) {
    let Some(Dialog::Checksums(view)) = &mut app_state.dialog else {
        return;
    };
    match code {
        KeyCode::Up => view.scroll = view.scroll.saturating_sub(1),
        KeyCode::Down => view.scroll = view.scroll.saturating_add(1),
        KeyCode::PageUp => view.scroll = view.scroll.saturating_sub(view.room),
        KeyCode::PageDown => view.scroll = view.scroll.saturating_add(view.room),
        KeyCode::Home => view.scroll = 0,
        // Held to what there is when it is drawn.
        KeyCode::End => view.scroll = usize::MAX,
        KeyCode::Char('c' | 'C') => {
            let text = view.report.to_copy();
            crate::utils::set_system_clipboard(&text);
            app_state.find_note = Some(if text.contains('\n') { t!("Copied the report").to_string() } else { t!("Copied: {text}", text) });
            app_state.clipboard = text;
        }

        KeyCode::Tab | KeyCode::Right => view.report.step(true),
        KeyCode::BackTab | KeyCode::Left => view.report.step(false),
        // Enter writes what was worked out; a check has nothing to write,
        // and Enter closes it as Esc does.
        KeyCode::Enter if view.report.shown().is_some() => write_checksums(app_state),
        KeyCode::Esc | KeyCode::Enter => app_state.dialog = None,
        _ => {}
    }
}

/// Enter on the checksum report: the checksum file written beside what it is
/// of, as sha256sum would write it, and landed on. What is already at its
/// name goes by F11's When destination exists, as Pack goes by it.
fn write_checksums(app_state: &mut AppState) {
    let Some(Dialog::Checksums(view)) = &app_state.dialog else {
        return;
    };
    let Some((dest, text)) = view.report.sums_file() else {
        return app_state.display_error(t!("Nothing to write: no checksum could be worked out").to_string());
    };
    let (dest, replacing) = match dest.symlink_metadata() {
        Err(_) => (dest, false),
        Ok(_) if app_state.options.on_existing == OnExisting::Overwrite => (dest, true),
        Ok(_) if app_state.options.on_existing == OnExisting::KeepBoth => (crate::fs_ops::free_name(&dest), false),
        Ok(_) => return app_state.display_error(t!("Already exists: {path} - Overwrite or Keep both under F11", path = dest.display())),
    };
    if let Err(e) = crate::fs_ops::write_whole(&dest, &text, replacing) {
        return app_state.display_error(t!("Cannot write {path}: {e}", path = dest.display(), e));
    }
    app_state.dialog = None;
    for side in Side::BOTH {
        if dest.parent() == Some(app_state.panel_dir(side).as_path()) {
            app_state.reload_panel(side, dest.file_name());
        }
    }
    app_state.find_note = Some(t!("Written: {name}", name = dest.file_name().unwrap_or_default().to_string_lossy()));
}

/// Shift+F3: which two files to compare. Two files selected in the panel you
/// are in, in the order it lists them; otherwise the file under the cursor,
/// against the one of the same name in the other panel, or failing that the
/// one under the cursor there. Each side of the comparison is the panel its
/// file came from.
pub(super) fn open_compare(app_state: &mut AppState) {
    let side = app_state.active_side;
    let file_at_cursor = |app_state: &AppState, side: Side| {
        let panel = app_state.panel(side);
        let (children, state, dir) = (&panel.children, &panel.state, &panel.dir);
        state.selected().and_then(|index| children.get(index)).filter(|item| !item.is_dir).map(|item| (item.name_os.clone(), item.path_in(dir)))
    };

    let panel = app_state.panel(side);
    let (children, selected, dir) = (&panel.children, &panel.selected, &panel.dir);
    let selected_files: Vec<PathBuf> = children.iter().filter(|item| !item.is_dir && selected.contains(&item.name_os)).map(|item| item.path_in(dir)).collect();
    if let [first, second] = &selected_files[..] {
        app_state.compare_anywhere(first.clone(), second.clone());
        return;
    }

    let Some((name, here)) = file_at_cursor(app_state, side) else {
        app_state.display_error(t!("Put the cursor on a file to compare, or select two").to_string());
        return;
    };
    let panel = app_state.panel(!side);
    let (other_children, other_dir) = (&panel.children, &panel.dir);
    let namesake = other_children.iter().find(|item| !item.is_dir && item.name_os == name).map(|item| item.path_in(other_dir));
    let Some(there) = namesake.or_else(|| file_at_cursor(app_state, !side).map(|(_, path)| path)) else {
        app_state.display_error(t!("Nothing to compare with: the other panel has no file of that name, nor one under its cursor").to_string());
        return;
    };
    if side.is_left() {
        app_state.compare_anywhere(here, there);
    } else {
        app_state.compare_anywhere(there, here);
    }
}

/// Ctrl+Shift+F5: a symbolic link to what is chosen, or with Tab a hard
/// link. For a single entry, file or directory, it opens on that name in the
/// other panel, ready to be given another; for several, on the other panel's
/// directory, a link in it for each under its own name. Always asked,
/// whatever F11 says about confirming copies: there is no destination to
/// take for granted.
pub(super) fn open_symlink(app_state: &mut AppState) {
    let sources = chosen_items(app_state);
    // A link to an entry of an archive would point at nothing on the disk.
    if sources.is_empty() || app_state.refuse_in_archive(app_state.active_side) {
        return;
    }
    let other = app_state.panel_dir(!app_state.active_side);
    let (default, into_dir) = match &sources[..] {
        [(source, _)] => (other.join(source.file_name().unwrap_or_default()), false),
        _ => (other, true),
    };
    let mut opened_with = default.to_string_lossy().into_owned();
    if into_dir && !opened_with.ends_with(std::path::is_separator) {
        opened_with.push(std::path::MAIN_SEPARATOR);
    }
    let mut input = TextInput::new();
    input.set(opened_with.clone());
    app_state.dialog = Some(Dialog::Symlink {
        sources,
        input,
        opened_with,
        default,
        hard: false,
    });
}

/// Enter on the symlink dialog. Read as F5 reads where to copy to, each
/// symbolic link pointing at its source by the absolute path. An entry that
/// cannot be linked - a directory, for a hard link - is passed over and
/// named, and the rest are still made.
pub(super) fn handle_symlink_confirm(app_state: &mut AppState) {
    let Some(Dialog::Symlink { sources, input, opened_with, default, hard }) = app_state.dialog.take() else {
        return;
    };
    let links = if input.text == opened_with {
        match &sources[..] {
            [(source, is_dir)] => Ok(vec![(source.clone(), default, *is_dir)]),
            _ => transfer_targets(&sources, &default, true),
        }
    } else if input.text.trim().is_empty() {
        return;
    } else {
        let base = &app_state.panel(app_state.active_side).dir;
        transfer_targets(&sources, &typed_path(&input.text, base), input.text.ends_with(std::path::is_separator))
    };
    // Made inside an archive: the other panel in one, or a path typed
    // through one.
    if let Ok(links) = &links
        && links.iter().any(|(_, link, _)| link.parent().is_some_and(|dir| crate::archive::locate(dir).is_some()))
    {
        app_state.display_error(read_only().to_string());
        return;
    }
    let links = match links {
        Ok(links) => links,
        Err(message) => {
            app_state.display_error(message);
            return;
        }
    };

    let mut failed = Vec::new();
    for (target, link, is_dir) in &links {
        let made = if hard { create_hard_link(target, link, *is_dir) } else { create_symlink(target, link, *is_dir) };
        if let Err(e) = made {
            failed.push(format!("{}: {}", link.display(), e));
        }
    }

    // A single link is landed on, in whichever panel shows where it went.
    let landed = match &links[..] {
        [(_, link, _)] if failed.is_empty() => link.parent().zip(link.file_name()),
        _ => None,
    };
    for side in Side::BOTH {
        let name = landed.filter(|(parent, _)| app_state.panel_dir(side) == *parent).map(|(_, name)| name);
        app_state.reload_panel(side, name);
    }
    match failed.len() {
        0 => {}
        1 if links.len() == 1 => app_state.display_error(t!("Cannot link {what}", what = failed[0])),
        count => app_state.display_error(t!("Could not link {count} of {total}. {first}", count, total = links.len(), first = failed[0])),
    }
}
