//! Keys, pastes and the mouse, each routed to what is on top: a running job, an
//! error, the open dialog, then the screen.

use crate::app::{AfterSave, Answer, AppState, Clashes, Dialog, FindFiles, PromptKind, Saved, Screen, Side, TextInput, TransferKind, read_only};
use crate::fs_ops::{check_destinations, create_directory, create_file, create_hard_link, create_symlink, is_plain_name, is_same_entry, path_exists, rename_path, transfer_targets, typed_path};
use crate::options::{OnExisting, SortKey};
use crate::strip::StripHit;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;
use ratatui::widgets::TableState;
use std::io::Result;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

mod file_ops;
mod launch;
mod mouse;
pub use mouse::LastClick;
mod panel;
mod screens;
#[cfg(test)]
mod tests;

pub(crate) use self::launch::{detach, open_with_default};

/// A mouse event as the terminal would send it, for drawing tests.
#[cfg(test)]
pub(crate) fn handle_mouse_for_tests(app_state: &mut AppState, event: MouseEvent) -> bool {
    mouse_to(app_state, event)
}

/// A key as the terminal would send it, for drawing tests.
#[cfg(test)]
pub(crate) fn handle_key_for_tests(app_state: &mut AppState, key: KeyEvent) -> bool {
    handle_key(app_state, key)
}
use self::{file_ops::*, launch::*, mouse::*, panel::*, screens::*};

pub fn handle_input(app_state: &mut AppState) -> Result<bool> {
    if !event::poll(app_state.frame_wait())? {
        return Ok(true);
    }
    let event = event::read()?;
    if setup_from_post(app_state, &event) {
        return Ok(true);
    }
    // Whatever wakes fm84 from the night drive, or skips the POST screen, does
    // only that.
    if matches!(event, Event::Key(_) | Event::Paste(_) | Event::Mouse(_)) && app_state.wake() {
        return Ok(true);
    }
    match event {
        // Windows reports a press and a release for every key. Acting on
        // releases too would run each action twice, and toggles would cancel
        // out. Repeats are kept so held keys still work.
        Event::Key(key) if key.kind != KeyEventKind::Release => return Ok(handle_key(app_state, key)),
        Event::Paste(text) => handle_paste(app_state, &text),
        Event::Mouse(mouse_event) => return Ok(mouse_to(app_state, mouse_event)),
        _ => {}
    }
    Ok(true)
}

/// Del on the POST screen opens F11, as SETUP. True if it did; any other key
/// skips the screen, as it wakes the night drive.
fn setup_from_post(app_state: &mut AppState, event: &Event) -> bool {
    let del = matches!(event, Event::Key(key) if key.code == KeyCode::Delete && key.kind != KeyEventKind::Release);
    if !del || app_state.post.take().is_none() {
        return false;
    }
    app_state.dialog = Some(Dialog::Options { editing: None });
    true
}

/// A key from Alt+W's phone, as if typed. Never one that quits: the phone has
/// no F10.
pub fn handle_remote_key(app_state: &mut AppState, key: KeyEvent) {
    if app_state.wake() {
        return;
    }
    handle_key(app_state, key);
}

/// Route a key to what is on top: a running job, then an error, then the open
/// dialog, then the screen. Each handles only its own keys, so nothing can act
/// on a key not meant for it. False to quit.
fn handle_key(app_state: &mut AppState, key: KeyEvent) -> bool {
    // The last search's result stays up until the next key.
    app_state.find_note = None;
    // Bursting rows are on their way out, the delete about to start: no key
    // gets in first.
    if app_state.explosion.is_some() {
        return true;
    }

    // A character with Ctrl or Alt is a chord, not text. Only bound chords act,
    // the rest are dropped instead of falling through as typed characters -
    // they would land in the edited file, a filename, or a yes/no prompt. AltGr
    // reports as Ctrl+Alt on Windows and does produce text (@, EUR, ...), so a
    // chord is a lone Ctrl or a lone Alt.
    if let KeyCode::Char(c) = key.code
        && key.modifiers.contains(KeyModifiers::CONTROL) != key.modifiers.contains(KeyModifiers::ALT)
    {
        handle_chord(app_state, c, key.modifiers);
        return true;
    }

    if app_state.workers.job.is_some() {
        return job_key(app_state, key);
    }
    // F10 means the same over everything else - except Alt+F10, the tree.
    if key.code == KeyCode::F(10) && !key.modifiers.contains(KeyModifiers::ALT) {
        app_state.stay_put = key.modifiers.contains(KeyModifiers::SHIFT);
        return !request_quit(app_state);
    }
    if app_state.error.is_some() {
        // An error covers whatever is behind it - a panel, the viewer, the
        // editor after a failed save, the options after a failed write. Esc or
        // Enter dismisses it and nothing else gets past: Space or a letter
        // would otherwise select or search in a hidden panel.
        if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
            app_state.reset_error();
        }
        return true;
    }
    if app_state.dialog.is_some() {
        return dialog_key(app_state, key);
    }
    match app_state.screen {
        Screen::Panels => panel_key(app_state, key),
        Screen::Viewer(_) => viewer_key(app_state, key),
        Screen::Editor(_) => editor_key(app_state, key),
        Screen::Diff(_) => diff_key(app_state, key),
        Screen::Treemap => treemap_key(app_state, key),
    }
    true
}

/// Ctrl or Alt with a character.
fn handle_chord(app_state: &mut AppState, c: char, modifiers: KeyModifiers) {
    // A dialog's field takes the usual text keys first.
    if modifiers == KeyModifiers::CONTROL && field_clipboard_key(app_state, c) {
        return;
    }
    // Not behind a dialog or error: the covered view could not show the key's
    // effect. Nor in a panel during a job, about to be reread.
    let clear = app_state.dialog.is_none() && app_state.error.is_none();
    let in_editor = clear && app_state.is_editing();
    let in_viewer = clear && app_state.is_viewing();
    // Not in a panel showing its tree, whose files are hidden.
    let in_panel = clear && app_state.workers.job.is_none() && matches!(app_state.screen, Screen::Panels) && !app_state.panel_busy(app_state.active_side) && app_state.panel(app_state.active_side).tree.is_none();

    // Alt+* inverts directories as well as files. Ctrl is an alias for
    // terminals that can report it; most send Ctrl+* as a bare * or not at all,
    // while Alt works everywhere.
    //
    // Alt+R in Find or Replace toggles the term between regex and text.
    let finding = matches!(app_state.dialog, Some(Dialog::Prompt(PromptKind::Find | PromptKind::Replace, _))) && app_state.error.is_none();
    if c == '*' && in_panel {
        app_state.invert_selection(true);
    } else if finding && modifiers.contains(KeyModifiers::ALT) && matches!(c, 'r' | 'R') {
        app_state.recall.find_regex = !app_state.recall.find_regex;
    } else if modifiers.contains(KeyModifiers::ALT) && (in_editor || in_viewer) && matches!(c, '[' | ']') {
        // The git gutter's changes, from one run to the next.
        app_state.git_change_step(c == ']');
    } else if modifiers.contains(KeyModifiers::ALT) {
        // Alt+1 to Alt+8 go to that tab, and Alt+9 to the last however many
        // there are - as in browsers.
        if in_panel && let Some(digit) = c.to_digit(10).filter(|&digit| digit > 0) {
            let side = app_state.active_side;
            let count = app_state.panel(side).tabs.list.len();
            let index = if digit == 9 { count - 1 } else { digit as usize - 1 };
            app_state.select_tab(side, index);
        }
        // Alt+A changes the selection's attributes, as in Total Commander.
        if in_panel && c == 'a' {
            let items = chosen_items(app_state);
            if !items.is_empty() && !app_state.refuse_in_archive(app_state.active_side) {
                app_state.open_attributes(items);
            }
        }
        // Alt+C copies the names of what Ctrl+C copies the paths of.
        if in_panel && c == 'c' {
            copy_names(app_state, false);
        }
        // Alt+H computes checksums, or verifies a checksum file.
        if in_panel && c == 'h' {
            open_checksums(app_state);
        }
        // Alt+P packs the selection into an archive.
        if in_panel && c == 'p' {
            open_pack(app_state);
        }
        // Alt+Q shares the selection with a phone, via a QR code.
        if in_panel && c == 'q' {
            let items = chosen_items(app_state);
            app_state.open_share(items);
        }
        // Alt+Shift+Q receives files from a phone into the panel's directory.
        if in_panel && c == 'Q' {
            app_state.open_receive();
        }
        // Alt+W makes a phone fm84's remote, or shows its code again.
        if in_panel && c == 'w' {
            app_state.open_remote();
        }
        // Alt+L locks the selection with a password, or unlocks it.
        if in_panel && c == 'l' {
            open_lock(app_state);
        }
        // Alt+V shares the clipboard with a phone, via a QR code.
        if in_panel && c == 'v' {
            app_state.open_phone_clipboard();
        }
        // Alt+N sends the selection to another fm84 on the network; Alt+Shift+N
        // listens for one sending here.
        if in_panel && c == 'n' {
            let items = chosen_items(app_state);
            app_state.open_null_modem_send(items);
        }
        if in_panel && c == 'N' {
            app_state.open_null_modem_listen();
        }
        // Alt+B adds the selection to the playing mixtape, or removes it from
        // the shown tape; Alt+Shift+B lists the tapes, or hides the shown one.
        if in_panel && c == 'b' {
            let items = chosen_items(app_state);
            app_state.basket_toggle(items);
        }
        if in_panel && c == 'B' {
            app_state.open_basket();
        } else if c == 'B' && modifiers.contains(KeyModifiers::ALT) && app_state.error.is_none() && matches!(&app_state.dialog, Some(Dialog::Mixtapes(list)) if list.naming.is_none()) {
            app_state.dialog = None;
        }
        // Alt+T: the system trash, entered like an archive.
        if in_panel && c == 't' {
            app_state.toggle_trash();
        }
        // Alt+Shift+G: a ghost hunt for files untouched in years.
        if in_panel && c == 'G' {
            app_state.hunt_ghosts();
        }
        // Alt+Shift+I: an impostor hunt for files not what their names say.
        if in_panel && c == 'I' {
            app_state.hunt_impostors();
        }
        // Alt+R: the directory's dossier.
        if in_panel && c == 'r' {
            app_state.open_dossier();
        }
        // Alt+G: git - stage, unstage, discard, or compare with HEAD.
        if in_panel && c == 'g' {
            let items = chosen_items(app_state);
            app_state.open_git(items);
        }
        // Alt+D: duplicate files.
        if in_panel && c == 'd' {
            app_state.find_duplicates();
        }
        // Alt+U: the space map as a screen, showing what takes the space.
        if in_panel && c == 'u' {
            app_state.open_treemap();
        }
        // Alt+J: jump to a visited directory by a few of its letters.
        if in_panel && c == 'j' {
            app_state.open_jumps();
        }
        // Alt+I sends the other panel to this one's directory.
        if in_panel && c == 'i' {
            app_state.same_dir_in_other_panel();
        }
        // Alt+M: the user's own commands, like F2 in Midnight Commander.
        if in_panel && c == 'm' {
            app_state.open_user_menu();
        }
        // Alt+S: synchronize the panels' directories.
        if in_panel && c == 's' {
            app_state.open_sync();
        }
        // Alt+O: the programs that can open the entry under the cursor.
        if in_panel && c == 'o' {
            open_cursor_with(app_state);
        }
    } else if in_editor && app_state.hex_edit().is_some() {
        // Bytes have no lines to find, select or comment.
        match c {
            's' => {
                save_then(app_state, AfterSave::Stay);
            }
            'g' => app_state.open_prompt(PromptKind::GoToOffset),
            'z' if !modifiers.contains(KeyModifiers::SHIFT) => app_state.hex_change(|hex| hex.undo_step(false)),
            'z' | 'Z' | 'y' | 'Y' => app_state.hex_change(|hex| hex.undo_step(true)),
            _ => {}
        }
    } else {
        match c {
            'f' if in_editor || in_viewer => app_state.open_prompt(PromptKind::Find),
            'g' if in_editor || in_viewer => app_state.open_prompt(PromptKind::GoToLine),
            // Replace in the editor; elsewhere Ctrl+R rereads the panels.
            'r' if in_editor => app_state.open_replace(),
            's' if in_editor => {
                save_then(app_state, AfterSave::Stay);
            }
            'a' if in_editor => app_state.editor_select_all(),
            // Ctrl+Z undoes; Ctrl+Shift+Z and Ctrl+Y redo.
            'z' if in_editor && !modifiers.contains(KeyModifiers::SHIFT) => app_state.editor_undo(),
            'z' | 'Z' if in_editor => app_state.editor_redo(),
            'y' | 'Y' if in_editor => app_state.editor_redo(),
            'c' if in_editor => app_state.editor_copy(),
            'c' if app_state.is_viewing() => app_state.viewer_copy(),
            'c' if in_panel => copy_names(app_state, true),
            // Ctrl+Z in a panel undoes the last rename, copy, move or trash.
            'z' if in_panel => app_state.undo_last(),
            // Ctrl+E: the directory's names as text in the editor.
            'e' if in_panel => app_state.open_dir_edit(),
            'x' if in_editor => app_state.editor_cut(),
            // Ctrl+/ toggles line comments. Most terminals send it as Ctrl+_,
            // which reads as Ctrl+7.
            '/' | '_' | '7' if in_editor => app_state.editor_toggle_comment(),
            'v' if in_editor => app_state.editor_paste(),
            // Ctrl+V in a panel: the clipboard as a new file there.
            'v' if in_panel => app_state.paste_as_file(),
            // Ctrl+R rereads both panels from disk.
            'r' if !app_state.is_modal_open() => {
                app_state.reload_panel(Side::Left, None);
                app_state.reload_panel(Side::Right, None);
            }
            // Ctrl+L, like a browser's address bar.
            'l' if in_panel => app_state.open_go_to(),
            // Ctrl+S, Total Commander's quick filter.
            's' if in_panel => app_state.open_filter_prompt(),
            // Ctrl+B, Total Commander's branch view.
            'b' if in_panel => app_state.toggle_flat(),
            // Ctrl+O opens the entry under the cursor as the system would, like
            // Shift+Enter where the terminal can send it.
            'o' if in_panel => open_cursor_externally(app_state),
            // Ctrl+P, the command palette; Ctrl+Shift+P too, as in editors,
            // where the terminal passes it on - kitty, WezTerm and Windows
            // Terminal keep it.
            'p' | 'P' if in_panel => app_state.open_palette(),
            // Ctrl+D, Total Commander's directory hotlist; pressed again it
            // closes.
            'd' if in_panel => app_state.open_bookmarks(),
            'd' if app_state.error.is_none() && matches!(app_state.dialog, Some(Dialog::Bookmarks { .. })) => app_state.dialog = None,
            // Ctrl+U swaps the panels, as in Midnight Commander.
            'u' if in_panel => app_state.swap_panels(),
            't' if in_panel => app_state.new_tab(),
            'w' if in_panel => {
                let side = app_state.active_side;
                let active = app_state.panel(side).tabs.active;
                app_state.close_tab(side, active);
            }
            _ => {}
        }
    }
}

/// While a copy, move or delete runs. False to quit.
fn job_key(app_state: &mut AppState, key: KeyEvent) -> bool {
    let Some(job) = app_state.workers.job.as_mut() else {
        return true;
    };
    let clash = job.clash.is_some();
    match key.code {
        // A clash, waiting on whether to overwrite. Enter is not an answer: a
        // habitual key press should not be the one that overwrites a file.
        KeyCode::Char('y') | KeyCode::Char('Y') if clash => job.answer(Answer::Overwrite),
        KeyCode::Char('n') | KeyCode::Char('N') if clash => job.answer(Answer::Skip),
        KeyCode::Char('a') | KeyCode::Char('A') if clash => job.answer(Answer::OverwriteAll),
        KeyCode::Char('s') | KeyCode::Char('S') if clash => job.answer(Answer::SkipAll),
        KeyCode::Char('o') | KeyCode::Char('O') if clash => job.answer(Answer::OverwriteOlder),
        KeyCode::Char('k') | KeyCode::Char('K') if clash => job.answer(Answer::KeepBoth),
        KeyCode::Char('b') | KeyCode::Char('B') if clash => job.answer(Answer::KeepBothAll),
        // Not enough room for what is about to be written: check again once
        // space is freed, or continue anyway. Enter is not an answer here
        // either.
        KeyCode::Char('r') | KeyCode::Char('R') if job.room.is_some() => job.answer(Answer::Retry),
        KeyCode::Char('c') | KeyCode::Char('C') if job.room.is_some() => job.answer(Answer::GoOn),
        // Too big for its destination in one file: split, or skip.
        KeyCode::Char('p') | KeyCode::Char('P') if job.too_big.is_some() => job.answer(Answer::Split),
        KeyCode::Char('s') | KeyCode::Char('S') if job.too_big.is_some() => job.answer(Answer::Skip),
        // A failed entry, waiting on what to do.
        KeyCode::Char('r') | KeyCode::Char('R') if job.problem.is_some() => job.answer(Answer::Retry),
        KeyCode::Char('s') | KeyCode::Char('S') if job.problem.is_some() => job.answer(Answer::Skip),
        KeyCode::Char('a') | KeyCode::Char('A') if job.problem.is_some() => job.answer(Answer::SkipAll),
        // Offered only for what the trash refused.
        KeyCode::Char('d') | KeyCode::Char('D') if job.problem.is_some() && job.kind == TransferKind::Trash => job.answer(Answer::Delete),
        KeyCode::Esc => app_state.cancel_transfer(),
        // The second F10 quits, abandoning the job mid-way. Required twice
        // because it is the way out of a transfer stuck writing to a dead disk,
        // where a cancel is never noticed - and because partial writes are left
        // behind. The first press only offers it: the job continues, and Esc
        // still stops it.
        KeyCode::F(10) if app_state.quit_armed => {
            app_state.stay_put = key.modifiers.contains(KeyModifiers::SHIFT);
            return false;
        }
        KeyCode::F(10) => app_state.quit_armed = true,
        // Nothing else means anything while a job runs: it would act on panels
        // about to be reread.
        _ => {}
    }
    true
}

/// A key for the open dialog. False to quit.
fn dialog_key(app_state: &mut AppState, key: KeyEvent) -> bool {
    let code = key.code;
    let yes = matches!(code, KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y'));
    let finding = match &app_state.dialog {
        Some(Dialog::FindFiles(find)) => Some(matches!(**find, FindFiles::Asking { .. })),
        _ => None,
    };
    let no = matches!(code, KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N'));

    match app_state.dialog.as_ref() {
        None => {}
        Some(Dialog::Help) => {
            let page = app_state.drawn.help_room.max(1) as isize;
            match code {
                KeyCode::Esc | KeyCode::F(1) => app_state.dialog = None,
                KeyCode::Down => scroll_help(app_state, 1),
                KeyCode::Up => scroll_help(app_state, -1),
                KeyCode::PageDown => scroll_help(app_state, page),
                KeyCode::PageUp => scroll_help(app_state, -page),
                KeyCode::Home => scroll_help(app_state, isize::MIN),
                KeyCode::End => scroll_help(app_state, isize::MAX),
                _ => {}
            }
        }
        Some(Dialog::Options { editing: Some(_) }) => match code {
            KeyCode::Esc => app_state.options_cancel_edit(),
            KeyCode::Enter => app_state.options_commit_edit(),
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Options { editing: None }) => match code {
            KeyCode::Esc | KeyCode::F(11) => app_state.dialog = None,
            KeyCode::Up => app_state.options_move(false),
            KeyCode::Down => app_state.options_move(true),
            KeyCode::PageUp => app_state.options_page(false),
            KeyCode::PageDown => app_state.options_page(true),
            KeyCode::Home => app_state.options_move_by(isize::MIN),
            KeyCode::End => app_state.options_move_by(isize::MAX),
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Right => app_state.options_change(true),
            KeyCode::Left => app_state.options_change(false),
            // E on the Info row: the commands that fill it.
            KeyCode::Char('e' | 'E') if crate::options::OPTION_ROWS[app_state.options_cursor] == crate::options::OptionRow::ColumnInfo => app_state.edit_columns(),
            // E on the Theme row: the file colours.
            KeyCode::Char('e' | 'E') if crate::options::OPTION_ROWS[app_state.options_cursor] == crate::options::OptionRow::Theme => app_state.edit_colors(),
            _ => {}
        },
        Some(Dialog::Rename(_)) => match code {
            KeyCode::Esc | KeyCode::F(2) => app_state.dialog = None,
            KeyCode::Enter => handle_rename(app_state),
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Create { .. }) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::F(7) => toggle_create(app_state, true),
            KeyCode::F(4) if key.modifiers.contains(KeyModifiers::SHIFT) => toggle_create(app_state, false),
            KeyCode::Enter => handle_create_confirm(app_state),
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Delete { .. }) if yes => handle_delete_confirm(app_state),
        // Y and N type into the destination; only Enter and Esc answer.
        Some(Dialog::Transfer { .. }) => match code {
            KeyCode::Enter => handle_transfer_confirm(app_state),
            KeyCode::Esc => app_state.dialog = None,
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Symlink { .. }) => match code {
            KeyCode::Enter => handle_symlink_confirm(app_state),
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Tab | KeyCode::BackTab => {
                if let Some(Dialog::Symlink { hard, .. }) = &mut app_state.dialog {
                    *hard = !*hard;
                }
            }
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Checksums(_)) => checksums_key(app_state, code),
        Some(Dialog::DirEdit(_)) => dir_edit_key(app_state, code),
        Some(Dialog::Dossier(_)) => dossier_key(app_state, code),
        // Closed, receiving stops.
        Some(Dialog::Receive(_)) => match code {
            KeyCode::Esc => app_state.close_receive(),
            KeyCode::Tab | KeyCode::BackTab => {
                let forward = code == KeyCode::Tab;
                if let Some(Dialog::Receive(view)) = &mut app_state.dialog {
                    view.step_address(forward);
                }
            }
            _ => {}
        },
        // Closed, the remote keeps running; S stops it.
        Some(Dialog::Remote) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Char('s' | 'S') => app_state.stop_remote(),
            KeyCode::Tab | KeyCode::BackTab => {
                let forward = code == KeyCode::Tab;
                if let Some(view) = &mut app_state.remote {
                    view.step_address(forward);
                }
            }
            _ => {}
        },
        // Closed, the clipboard is no longer shared.
        Some(Dialog::PhoneClipboard(_)) => match code {
            KeyCode::Esc => app_state.close_phone_clipboard(),
            KeyCode::Tab | KeyCode::BackTab => {
                let forward = code == KeyCode::Tab;
                if let Some(Dialog::PhoneClipboard(view)) = &mut app_state.dialog {
                    view.step_address(forward);
                }
            }
            _ => {}
        },
        // Closed, listening stops. Y and N answer an asking sender.
        Some(Dialog::NullModemListen(view)) => {
            let asking = view.asking.is_some();
            match code {
                KeyCode::Esc if asking => app_state.answer_null_modem(false),
                KeyCode::Esc => app_state.close_null_modem_listen(),
                KeyCode::Char('y' | 'Y') | KeyCode::Enter if asking => app_state.answer_null_modem(true),
                KeyCode::Char('n' | 'N') if asking => app_state.answer_null_modem(false),
                _ => {}
            }
        }
        Some(Dialog::NullModemPick(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Up => app_state.move_null_modem_cursor(-1),
            KeyCode::Down => app_state.move_null_modem_cursor(1),
            KeyCode::Enter => app_state.send_null_modem(),
            _ => {}
        },
        // Closed, the share stops.
        Some(Dialog::Share(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            // Another machine address, for a phone on another of its networks.
            KeyCode::Tab | KeyCode::BackTab => {
                let forward = code == KeyCode::Tab;
                if let Some(Dialog::Share(view)) = &mut app_state.dialog {
                    view.step_address(forward);
                }
            }
            _ => {}
        },
        Some(Dialog::Git { discarding: true, .. }) if yes => app_state.git_act(crate::app::GitAction::Discard),
        Some(Dialog::Git { discarding: true, .. }) if no => app_state.dialog = None,
        Some(Dialog::Git { discarding: false, .. }) => match code {
            KeyCode::Char('s' | 'S') => app_state.git_act(crate::app::GitAction::Stage),
            KeyCode::Char('u' | 'U') => app_state.git_act(crate::app::GitAction::Unstage),
            KeyCode::Char('d' | 'D') => app_state.git_act(crate::app::GitAction::Discard),
            KeyCode::Char('c' | 'C') => app_state.git_compare_head(),
            KeyCode::Char('r' | 'R') => app_state.ask_revision(),
            KeyCode::Esc => app_state.dialog = None,
            _ => {}
        },
        // Typing narrows the list; arrows move through it.
        Some(Dialog::Revision(_)) => match code {
            KeyCode::Enter => app_state.open_revision(),
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Up => app_state.move_revision_cursor(-1),
            KeyCode::Down => app_state.move_revision_cursor(1),
            KeyCode::PageUp => app_state.move_revision_cursor(-10),
            KeyCode::PageDown => app_state.move_revision_cursor(10),
            KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete => {
                edit_text(app_state, key);
                app_state.revisions_typed();
            }
            _ => edit_text(app_state, key),
        },
        // Up and Down move between the name and the options; on an option,
        // Space and the arrows change it, and on the name they type.
        Some(Dialog::Pack(form)) => match code {
            KeyCode::Enter => handle_pack_confirm(app_state),
            KeyCode::Tab => cycle_pack_format(app_state),
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Up => move_pack_focus(app_state, false),
            KeyCode::Down => move_pack_focus(app_state, true),
            _ if form.on_field() => edit_text(app_state, key),
            KeyCode::Char(' ') | KeyCode::Right => change_pack_option(app_state, true),
            KeyCode::Left => change_pack_option(app_state, false),
            _ => {}
        },
        // Every row is a field: Up, Down and Tab move between them.
        Some(Dialog::Lock(_)) => match code {
            KeyCode::Enter => handle_lock_confirm(app_state),
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Up | KeyCode::BackTab => move_lock_focus(app_state, false),
            KeyCode::Down | KeyCode::Tab => move_lock_focus(app_state, true),
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Password(_)) => match code {
            KeyCode::Enter => app_state.confirm_password(),
            KeyCode::Esc => app_state.dialog = None,
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Extract { .. }) => match code {
            KeyCode::Enter => handle_extract_confirm(app_state),
            KeyCode::Esc => app_state.dialog = None,
            _ => edit_text(app_state, key),
        },
        Some(Dialog::LargeFile(_)) if yes => app_state.confirm_large_file(),
        Some(Dialog::Delete { .. } | Dialog::LargeFile(_)) if no => app_state.dialog = None,
        Some(&Dialog::SaveChanges { then_quit }) => match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                // Save and close - unless the save fails, when closing would
                // discard the edits. The editor stays, error over it, and a
                // quit that asked first proceeds only once the edits are safe.
                app_state.dialog = None;
                return save_then(app_state, if then_quit { AfterSave::Quit } else { AfterSave::Close });
            }
            KeyCode::Char('n') | KeyCode::Char('N') => {
                // Discard and close, and quit if F10 asked.
                app_state.dialog = None;
                app_state.close_editor();
                return !then_quit;
            }
            // Back to the editor - and stay, if F10 asked.
            KeyCode::Esc => app_state.dialog = None,
            _ => {}
        },
        // A match asked about while replacing. Enter is not an answer: a
        // habitual key press should not be the one that changes the text.
        Some(Dialog::Replacing { replaced, .. }) => {
            let replaced = *replaced;
            match code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    app_state.replace_step(true);
                }
                KeyCode::Char('n') | KeyCode::Char('N') => {
                    app_state.replace_step(false);
                }
                KeyCode::Char('a') | KeyCode::Char('A') => app_state.replace_all(),
                KeyCode::Esc => app_state.finish_replace(replaced),
                _ => {}
            }
        }
        // Changed on disk since the editor read it: overwrite anyway, reload,
        // or return to the edits.
        Some(&Dialog::DiskChanged { then, now, .. }) => match code {
            KeyCode::Char('o') | KeyCode::Char('O') => {
                app_state.dialog = None;
                match app_state.editor_save_over() {
                    Ok(()) => return after_save(app_state, then),
                    Err(e) => app_state.display_error(e),
                }
            }
            // Only while there is a file to read.
            KeyCode::Char('r') | KeyCode::Char('R') if now.is_some() => {
                app_state.dialog = None;
                if let Err(e) = app_state.editor_reload() {
                    app_state.display_error(e);
                }
            }
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => app_state.dialog = None,
            _ => {}
        },
        Some(Dialog::MultiRename(rename)) => {
            let on_case = rename.focus == crate::app::CASE_ROW;
            let page = rename.room.max(1) as isize;
            match code {
                KeyCode::Esc => app_state.dialog = None,
                KeyCode::Enter => app_state.apply_multi_rename(),
                KeyCode::Tab | KeyCode::Down => app_state.multi_rename_switch_field(true),
                KeyCode::BackTab | KeyCode::Up => app_state.multi_rename_switch_field(false),
                KeyCode::PageUp => app_state.multi_rename_scroll(-page),
                KeyCode::PageDown => app_state.multi_rename_scroll(page),
                KeyCode::Left if on_case => app_state.multi_rename_case(false),
                KeyCode::Right | KeyCode::Char(' ') if on_case => app_state.multi_rename_case(true),
                _ if on_case => {}
                _ => edit_text(app_state, key),
            }
        }
        Some(Dialog::Attributes(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => app_state.apply_attributes(),
            KeyCode::Tab | KeyCode::Down => app_state.attributes_switch_field(true),
            KeyCode::BackTab | KeyCode::Up => app_state.attributes_switch_field(false),
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Bookmarks { .. }) => {
            let shift = key.modifiers.contains(KeyModifiers::SHIFT);
            match code {
                KeyCode::Esc => app_state.dialog = None,
                KeyCode::Enter => app_state.go_to_bookmark(),
                KeyCode::Up if shift => app_state.shift_bookmark(true),
                KeyCode::Down if shift => app_state.shift_bookmark(false),
                KeyCode::Up => app_state.move_bookmark_cursor(-1),
                KeyCode::Down => app_state.move_bookmark_cursor(1),
                KeyCode::Home => app_state.move_bookmark_cursor(isize::MIN),
                KeyCode::End => app_state.move_bookmark_cursor(isize::MAX),
                KeyCode::Insert | KeyCode::Char('a') | KeyCode::Char('A') => app_state.add_bookmark(),
                KeyCode::Delete | KeyCode::Char('d') | KeyCode::Char('D') => app_state.remove_bookmark(),
                // 1 to 9 go straight to that one.
                KeyCode::Char(c @ '1'..='9') => {
                    let wanted = c as usize - '1' as usize;
                    if let Some(Dialog::Bookmarks { list, index }) = &mut app_state.dialog
                        && wanted < list.len()
                    {
                        *index = wanted;
                        app_state.go_to_bookmark();
                    }
                }
                _ => {}
            }
        }
        Some(Dialog::Mixtapes(list)) if list.naming.is_some() => match code {
            KeyCode::Esc => app_state.cancel_mixtape_name(),
            KeyCode::Enter => app_state.commit_mixtape_name(),
            _ => edit_text(app_state, key),
        },
        Some(Dialog::Mixtapes(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => app_state.show_mixtape(),
            KeyCode::Char(' ') => app_state.play_mixtape(),
            KeyCode::Up => app_state.move_mixtape_cursor(-1),
            KeyCode::Down => app_state.move_mixtape_cursor(1),
            KeyCode::Home => app_state.move_mixtape_cursor(isize::MIN),
            KeyCode::End => app_state.move_mixtape_cursor(isize::MAX),
            KeyCode::Insert | KeyCode::Char('n' | 'N') => app_state.name_mixtape(false),
            KeyCode::F(2) | KeyCode::Char('r' | 'R') => app_state.name_mixtape(true),
            KeyCode::Delete | KeyCode::Char('d' | 'D') => app_state.remove_mixtape(),
            // 1 to 9 show that one at once.
            KeyCode::Char(c @ '1'..='9') => {
                let wanted = c as usize - '1' as usize;
                if wanted < app_state.tapes.tapes.len() {
                    app_state.move_mixtape_cursor(isize::MIN);
                    app_state.move_mixtape_cursor(wanted as isize);
                    app_state.show_mixtape();
                }
            }
            _ => {}
        },
        Some(Dialog::UserMenu(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => run_user_menu_entry(app_state),
            KeyCode::Up => app_state.move_user_menu_cursor(-1),
            KeyCode::Down => app_state.move_user_menu_cursor(1),
            KeyCode::Home => app_state.move_user_menu_cursor(isize::MIN),
            KeyCode::End => app_state.move_user_menu_cursor(isize::MAX),
            KeyCode::Char('e') | KeyCode::Char('E') => app_state.edit_user_menu(),
            // 1 to 9 run that one at once.
            KeyCode::Char(c @ '1'..='9') => {
                let wanted = c as usize - '1' as usize;
                if let Some(Dialog::UserMenu(menu)) = &mut app_state.dialog
                    && wanted < menu.entries.len()
                {
                    menu.index = wanted;
                    run_user_menu_entry(app_state);
                }
            }
            _ => {}
        },
        Some(Dialog::Sync(plan)) => {
            use crate::app::SyncAction;
            let page = plan.room.max(1) as isize;
            match code {
                KeyCode::Esc => app_state.dialog = None,
                KeyCode::Enter => app_state.run_sync(),
                KeyCode::Up => app_state.sync_move(-1),
                KeyCode::Down => app_state.sync_move(1),
                KeyCode::PageUp => app_state.sync_move(-page),
                KeyCode::PageDown => app_state.sync_move(page),
                KeyCode::Home => app_state.sync_move(isize::MIN),
                KeyCode::End => app_state.sync_move(isize::MAX),
                KeyCode::Right => app_state.sync_set(SyncAction::ToRight),
                KeyCode::Left => app_state.sync_set(SyncAction::ToLeft),
                KeyCode::Delete | KeyCode::Char('d') | KeyCode::Char('D') => app_state.sync_set(SyncAction::DeleteLeft),
                KeyCode::Char(' ') | KeyCode::Char('=') => app_state.sync_set(SyncAction::Skip),
                KeyCode::Char('>') => app_state.sync_mirror(Some(Side::Right)),
                KeyCode::Char('<') => app_state.sync_mirror(Some(Side::Left)),
                KeyCode::Char('r') | KeyCode::Char('R') => app_state.sync_mirror(None),
                _ => {}
            }
        }
        Some(Dialog::OpenWith(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => app_state.open_with_chosen(),
            KeyCode::Up => app_state.move_open_with_cursor(-1),
            KeyCode::Down => app_state.move_open_with_cursor(1),
            KeyCode::Home => app_state.move_open_with_cursor(isize::MIN),
            KeyCode::End => app_state.move_open_with_cursor(isize::MAX),
            KeyCode::Char('e') | KeyCode::Char('E') => app_state.edit_associations(),
            KeyCode::Char(c @ '1'..='9') => {
                let wanted = c as usize - '1' as usize;
                if let Some(Dialog::OpenWith(menu)) = &mut app_state.dialog
                    && wanted < menu.openers.len()
                {
                    menu.index = wanted;
                    app_state.open_with_chosen();
                }
            }
            _ => {}
        },
        // Typing narrows the list, arrows move through it, and Enter presses
        // the chosen command's key - as if typed, so it does exactly what the
        // key does.
        Some(Dialog::Palette(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => {
                if let Some(key) = app_state.take_palette_key() {
                    return handle_key(app_state, key);
                }
            }
            KeyCode::Up => app_state.move_palette_cursor(-1),
            KeyCode::Down => app_state.move_palette_cursor(1),
            KeyCode::PageUp => app_state.move_palette_cursor(-10),
            KeyCode::PageDown => app_state.move_palette_cursor(10),
            KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete => {
                edit_text(app_state, key);
                app_state.palette_typed();
            }
            _ => edit_text(app_state, key),
        },
        // Typing narrows the list; arrows move through it.
        Some(Dialog::History(_)) => {
            let page = 10;
            match code {
                KeyCode::Esc => app_state.dialog = None,
                KeyCode::Enter => app_state.go_to_history(),
                KeyCode::Up => app_state.move_history_cursor(-1),
                KeyCode::Down => app_state.move_history_cursor(1),
                KeyCode::PageUp => app_state.move_history_cursor(-page),
                KeyCode::PageDown => app_state.move_history_cursor(page),
                KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete => {
                    edit_text(app_state, key);
                    app_state.history_typed();
                }
                _ => edit_text(app_state, key),
            }
        }
        Some(Dialog::Branches(_)) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => app_state.switch_branch(),
            KeyCode::Up => app_state.move_branch_cursor(-1),
            KeyCode::Down => app_state.move_branch_cursor(1),
            KeyCode::PageUp => app_state.move_branch_cursor(-10),
            KeyCode::PageDown => app_state.move_branch_cursor(10),
            KeyCode::Home => app_state.move_branch_cursor(isize::MIN),
            KeyCode::End => app_state.move_branch_cursor(isize::MAX),
            _ => {}
        },
        Some(Dialog::DrivePicker { .. }) => match code {
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => app_state.confirm_drive_picker(),
            KeyCode::F(1) | KeyCode::F(2) | KeyCode::Right | KeyCode::Down => app_state.move_drive_picker(true),
            KeyCode::Left | KeyCode::Up => app_state.move_drive_picker(false),
            _ => {}
        },
        // Find files: first the query, then the results. Esc closes either,
        // stopping a running search.
        Some(Dialog::FindFiles(find)) if finding == Some(true) => {
            let on_regex = matches!(find.as_ref(), FindFiles::Asking(form) if form.focus == crate::app::FIND_REGEX_ROW);
            match code {
                KeyCode::Esc => app_state.dialog = None,
                KeyCode::Enter => app_state.start_find_files(),
                KeyCode::Tab | KeyCode::Down => app_state.find_files_switch_field(true),
                KeyCode::BackTab | KeyCode::Up => app_state.find_files_switch_field(false),
                KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if on_regex => app_state.find_files_toggle_regex(),
                _ if on_regex => {}
                _ => edit_text(app_state, key),
            }
        }
        Some(Dialog::FindFiles(_)) => {
            let page = app_state.drawn.find_files_page.max(1) as isize;
            match code {
                KeyCode::Esc => app_state.dialog = None,
                KeyCode::Enter => app_state.find_files_go(),
                KeyCode::Char('f') | KeyCode::Char('F') => app_state.feed_find_files(),
                KeyCode::Up => app_state.find_files_move(-1),
                KeyCode::Down => app_state.find_files_move(1),
                KeyCode::PageUp => app_state.find_files_move(-page),
                KeyCode::PageDown => app_state.find_files_move(page),
                KeyCode::Home => app_state.find_files_move(isize::MIN),
                KeyCode::End => app_state.find_files_move(isize::MAX),
                _ => {}
            }
        }
        // Find or go-to-line at the foot of the viewer or editor, or a
        // selection pattern at the foot of the panels.
        Some(&Dialog::Prompt(kind, _)) => match code {
            KeyCode::Esc if kind == PromptKind::Filter => app_state.cancel_filter_prompt(),
            KeyCode::Esc => app_state.dialog = None,
            KeyCode::Enter => app_state.confirm_prompt(),
            KeyCode::Char(c) if kind == PromptKind::GoToLine && !c.is_ascii_digit() => {}
            KeyCode::Char(c) if kind == PromptKind::GoToOffset && !c.is_ascii_hexdigit() && !matches!(c, 'x' | 'X' | 'h' | 'H') => {}
            KeyCode::Tab if kind == PromptKind::GoTo => app_state.complete_go_to(),
            _ => {
                edit_text(app_state, key);
                app_state.filter_typed();
            }
        },
        Some(_) => {}
    }
    true
}

/// The keys that edit a dialog's text line: characters, Backspace and Delete,
/// and cursor movement.
fn edit_text(app_state: &mut AppState, key: KeyEvent) {
    let Some(input) = app_state.dialog_input() else {
        return;
    };
    let selecting = key.modifiers.contains(KeyModifiers::SHIFT);
    match key.code {
        KeyCode::Char(c) => input.insert(c),
        KeyCode::Backspace => input.backspace(),
        KeyCode::Delete => input.delete_forward(),
        KeyCode::Left => input.move_left_selecting(selecting),
        KeyCode::Right => input.move_right_selecting(selecting),
        KeyCode::Home => input.move_home_selecting(selecting),
        KeyCode::End => input.move_end_selecting(selecting),
        _ => {}
    }
}

/// Ctrl+A, Ctrl+C, Ctrl+X and Ctrl+V in a dialog's field: select it all, copy
/// or cut the selection - to fm84's clipboard and, by the terminal, the
/// system's - and paste the system clipboard, or fm84's where that cannot be
/// read. A password is never copied out. True if the key was one of them.
fn field_clipboard_key(app_state: &mut AppState, c: char) -> bool {
    if app_state.error.is_some() || !matches!(c, 'a' | 'c' | 'x' | 'v') {
        return false;
    }
    let secret = app_state.dialog_field_is_secret();
    let Some(input) = app_state.dialog_input() else {
        return false;
    };
    match c {
        'a' => input.select_all(),
        'c' | 'x' => {
            let Some(text) = input.selected_text().filter(|_| !secret) else {
                return true;
            };
            if c == 'x' {
                input.delete_selection();
            }
            crate::utils::set_system_clipboard(&text);
            app_state.clipboard = text;
        }
        _ => {
            let text = crate::utils::read_system_clipboard(64 * 1024).filter(|text| !text.is_empty()).unwrap_or_else(|| app_state.clipboard.clone());
            if let Some(input) = app_state.dialog_input() {
                input.insert_text(&text);
            }
        }
    }
    // What narrows as it is typed narrows to this too.
    app_state.filter_typed();
    app_state.history_typed();
    app_state.revisions_typed();
    app_state.palette_typed();
    true
}

/// Bracketed paste: the terminal delivers the system clipboard as one event
/// instead of a burst of keystrokes.
fn handle_paste(app_state: &mut AppState, text: &str) {
    // Nothing behind an error takes it.
    if app_state.error.is_some() {
        return;
    }
    if let Some(input) = app_state.dialog_input() {
        // One line: a pasted newline would end it, so none go in.
        input.insert_text(text);
        app_state.filter_typed();
        app_state.history_typed();
        app_state.revisions_typed();
        app_state.palette_typed();
    } else if app_state.dialog.is_none() && app_state.is_editing() {
        app_state.editor_insert_text(text);
    }
}

/// Scroll F1's list by `lines`, no further than bringing its last line into
/// view at the bottom.
fn scroll_help(app_state: &mut AppState, lines: isize) {
    let rows = app_state.drawn.help_rows.unwrap_or_else(|| crate::ui::help_lines(&app_state.scores).len());
    let last = rows.saturating_sub(app_state.drawn.help_room);
    app_state.help_scroll = app_state.help_scroll.saturating_add_signed(lines).min(last);
}

/// Save the editor's file, then continue to `then`. If something else wrote the
/// file since it was read, nothing is saved yet: the question appears instead,
/// and its answer continues to `then`. A failed save leaves the editor open,
/// edits intact, with the error over it. False to quit.
fn save_then(app_state: &mut AppState, then: AfterSave) -> bool {
    match app_state.editor_save() {
        Ok(Saved::Done) => after_save(app_state, then),
        // The plan is up; Enter on it closes the editor, Esc returns to it.
        Ok(Saved::Planned) => true,
        Ok(Saved::ChangedOnDisk { opened, now }) => {
            app_state.dialog = Some(Dialog::DiskChanged { then, opened, now });
            true
        }
        Err(e) => {
            app_state.display_error(e);
            true
        }
    }
}

/// What follows a save once the file is written. False to quit.
fn after_save(app_state: &mut AppState, then: AfterSave) -> bool {
    match then {
        AfterSave::Stay => true,
        AfterSave::Close => {
            app_state.close_editor();
            true
        }
        AfterSave::Quit => {
            app_state.close_editor();
            false
        }
    }
}

/// F10: true to quit now. Unsaved editor edits are asked about first, whatever
/// else is on screen - a find prompt or an error over the editor included - and
/// that answer completes the quit.
fn request_quit(app_state: &mut AppState) -> bool {
    if !app_state.editor_is_modified() {
        return true;
    }
    app_state.reset_error();
    app_state.dialog = Some(Dialog::SaveChanges { then_quit: true });
    false
}
