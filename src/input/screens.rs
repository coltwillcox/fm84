//! Keys for the screens that replace the panels: viewer, diff and editor.

use super::*;

pub(super) fn viewer_key(app_state: &mut AppState, key: KeyEvent) {
    match key.code {
        // Esc is the only way out, of the viewer and of F4's binary-file
        // notice.
        KeyCode::Esc => app_state.close_viewer(),
        // F3 and Shift+F3 step through matches, as in most editors - so F3
        // cannot also close the viewer.
        KeyCode::F(3) => app_state.find(!key.modifiers.contains(KeyModifiers::SHIFT), false),
        KeyCode::Char('x') | KeyCode::Char('X') => app_state.viewer_next_mode(),
        // F fits or fills a picture, and follows growing text.
        KeyCode::Char('f') | KeyCode::Char('F') if app_state.viewer_shows_image() => app_state.viewer_toggle_fill(),
        KeyCode::Char('f') | KeyCode::Char('F') => app_state.viewer_toggle_follow(),
        // Wrap long lines, or scroll sideways.
        KeyCode::Char('w') | KeyCode::Char('W') => app_state.viewer_toggle_wrap(),
        // Zoom a picture. The unshifted keys count too, so one key works on
        // both the keypad and the main row.
        KeyCode::Char('+') | KeyCode::Char('=') => app_state.viewer_zoom(true),
        KeyCode::Char('-') | KeyCode::Char('_') => app_state.viewer_zoom(false),
        // The git gutter's changes, like Alt+] and Alt+[ - for terminals that
        // send Alt+[ as the start of another key.
        KeyCode::Down if key.modifiers.contains(KeyModifiers::ALT) => app_state.git_change_step(true),
        KeyCode::Up if key.modifiers.contains(KeyModifiers::ALT) => app_state.git_change_step(false),
        KeyCode::Down => app_state.viewer_scroll_down(),
        KeyCode::Up => app_state.viewer_scroll_up(),
        // Back and forward through the file's git history.
        KeyCode::Left if key.modifiers.contains(KeyModifiers::ALT) => app_state.viewer_step_history(true),
        KeyCode::Right if key.modifiers.contains(KeyModifiers::ALT) => app_state.viewer_step_history(false),
        KeyCode::Left => app_state.viewer_scroll_left(),
        KeyCode::Right => app_state.viewer_scroll_right(),
        // On a picture these step through the folder: with the whole picture on
        // screen there is nothing to page, and the arrows and mouse still pan
        // it otherwise.
        KeyCode::PageDown if app_state.viewer_shows_image() => app_state.viewer_step_image(true),
        KeyCode::PageUp if app_state.viewer_shows_image() => app_state.viewer_step_image(false),
        KeyCode::PageDown => app_state.viewer_page_down(),
        KeyCode::PageUp => app_state.viewer_page_up(),
        KeyCode::Home => app_state.viewer_home(),
        KeyCode::End => app_state.viewer_end(),
        _ => {}
    }
}

/// Two files side by side. F3 and Shift+F3 go to the next and previous
/// difference, like matches in the viewer; N and P too.
pub(super) fn diff_key(app_state: &mut AppState, key: KeyEvent) {
    let page = app_state.drawn.diff_viewport_height.max(1) as isize;
    match key.code {
        KeyCode::Esc => app_state.close_diff(),
        KeyCode::F(3) => {
            let forward = !key.modifiers.contains(KeyModifiers::SHIFT);
            if let Some(state) = app_state.diff_mut() {
                state.step(forward);
            }
        }
        KeyCode::Char('n') | KeyCode::Char('N') => {
            if let Some(state) = app_state.diff_mut() {
                state.step(true);
            }
        }
        KeyCode::Char('p') | KeyCode::Char('P') => {
            if let Some(state) = app_state.diff_mut() {
                state.step(false);
            }
        }
        KeyCode::Down => app_state.diff_scroll(1, 0),
        KeyCode::Up => app_state.diff_scroll(-1, 0),
        KeyCode::PageDown => app_state.diff_scroll(page, 0),
        KeyCode::PageUp => app_state.diff_scroll(-page, 0),
        KeyCode::Home => app_state.diff_scroll(isize::MIN, isize::MIN),
        KeyCode::End => app_state.diff_scroll(isize::MAX, 0),
        KeyCode::Left => app_state.diff_scroll(0, -4),
        KeyCode::Right => app_state.diff_scroll(0, 4),
        _ => {}
    }
}

pub(super) fn editor_key(app_state: &mut AppState, key: KeyEvent) {
    if app_state.hex_edit().is_some() {
        if !hex_key(app_state, key) {
            match key.code {
                KeyCode::Esc if app_state.editor_is_modified() => app_state.dialog = Some(Dialog::SaveChanges { then_quit: false }),
                KeyCode::Esc => app_state.close_editor(),
                KeyCode::F(2) => {
                    save_then(app_state, AfterSave::Stay);
                }
                _ => {}
            }
        }
        return;
    }
    if let Some(state) = app_state.editor_mut() {
        state.auto_scroll = true;
    }
    // Shift turns a cursor move into a selection; without it the selection is
    // dropped.
    let extend = key.modifiers.contains(KeyModifiers::SHIFT);
    match key.code {
        KeyCode::Esc => {
            if app_state.editor_is_modified() {
                app_state.dialog = Some(Dialog::SaveChanges { then_quit: false });
            } else {
                app_state.close_editor();
            }
        }
        KeyCode::F(2) => {
            save_then(app_state, AfterSave::Stay);
        }
        KeyCode::F(3) => app_state.find(!extend, false),
        // F4 replaces, as in MC's editor; Ctrl+R too.
        KeyCode::F(4) => app_state.open_replace(),
        KeyCode::Down if key.modifiers.contains(KeyModifiers::ALT) => app_state.git_change_step(true),
        KeyCode::Up if key.modifiers.contains(KeyModifiers::ALT) => app_state.git_change_step(false),
        KeyCode::Up => {
            app_state.editor_prepare_move(extend);
            app_state.editor_cursor_up();
        }
        KeyCode::Down => {
            app_state.editor_prepare_move(extend);
            app_state.editor_cursor_down();
        }
        KeyCode::Left => {
            app_state.editor_prepare_move(extend);
            app_state.editor_cursor_left();
        }
        KeyCode::Right => {
            app_state.editor_prepare_move(extend);
            app_state.editor_cursor_right();
        }
        KeyCode::Home => {
            app_state.editor_prepare_move(extend);
            app_state.editor_home();
        }
        KeyCode::End => {
            app_state.editor_prepare_move(extend);
            app_state.editor_end();
        }
        KeyCode::PageUp => {
            app_state.editor_prepare_move(extend);
            app_state.editor_page_up();
        }
        KeyCode::PageDown => {
            app_state.editor_prepare_move(extend);
            app_state.editor_page_down();
        }
        KeyCode::Enter => app_state.editor_enter(),
        KeyCode::Backspace => app_state.editor_backspace(),
        // CUA aliases, which bypass the Ctrl-chord gate.
        KeyCode::Insert if key.modifiers.contains(KeyModifiers::CONTROL) => app_state.editor_copy(),
        KeyCode::Insert if extend => app_state.editor_paste(),
        KeyCode::Delete if extend => app_state.editor_cut(),
        KeyCode::Delete => app_state.editor_delete(),
        // Tab indents selected lines instead of replacing them, and Shift+Tab
        // outdents them, or the cursor's line.
        KeyCode::Tab if app_state.editor_spans_lines() => app_state.editor_indent(true),
        KeyCode::BackTab => app_state.editor_indent(false),
        KeyCode::Tab => app_state.editor_insert_char('\t'),
        KeyCode::Char(c) => app_state.editor_insert_char(c),
        _ => {}
    }
}

/// Keys in the hex editor that are its own; false for the rest, which are
/// as in the text editor: Esc, F2.
fn hex_key(app_state: &mut AppState, key: KeyEvent) -> bool {
    let per_line = app_state.hex_per_line() as isize;
    let page = per_line * app_state.drawn.editor_viewport_height.max(1) as isize;
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let in_text = app_state.hex_edit().is_some_and(|hex| hex.in_text);
    match key.code {
        KeyCode::Left => app_state.hex_change(|hex| hex.step(-1)),
        KeyCode::Right => app_state.hex_change(|hex| hex.step(1)),
        KeyCode::Up => app_state.hex_change(|hex| hex.step(-per_line)),
        KeyCode::Down => app_state.hex_change(|hex| hex.step(per_line)),
        KeyCode::PageUp => app_state.hex_change(|hex| hex.step(-page)),
        KeyCode::PageDown => app_state.hex_change(|hex| hex.step(page)),
        KeyCode::Home if ctrl => app_state.hex_change(|hex| hex.go_to(0)),
        KeyCode::End if ctrl => app_state.hex_change(|hex| hex.go_to(usize::MAX)),
        KeyCode::Home => app_state.hex_change(|hex| hex.go_to(hex.cursor - hex.cursor % per_line as usize)),
        KeyCode::End => app_state.hex_change(|hex| hex.go_to(hex.cursor - hex.cursor % per_line as usize + per_line as usize - 1)),
        KeyCode::Tab | KeyCode::BackTab => app_state.hex_change(|hex| {
            hex.in_text = !hex.in_text;
            hex.low_nibble = false;
        }),
        KeyCode::Char(c) if in_text && c.is_ascii() && !c.is_ascii_control() => app_state.hex_change(|hex| hex.type_byte(c as u8)),
        KeyCode::Char(c) if !in_text => {
            if let Some(digit) = crate::app::hex_digit(c) {
                app_state.hex_change(|hex| hex.type_digit(digit));
            }
        }
        _ => return false,
    }
    true
}

/// Alt+U's space map: arrows between blocks, Enter into a directory (or back to
/// the panel on a file), Backspace up.
pub(super) fn treemap_key(app_state: &mut AppState, key: KeyEvent) {
    use crate::treemap::Direction;
    match key.code {
        KeyCode::Esc => app_state.close_treemap(),
        KeyCode::Left => app_state.treemap_move(Direction::Left),
        KeyCode::Right => app_state.treemap_move(Direction::Right),
        KeyCode::Up => app_state.treemap_move(Direction::Up),
        KeyCode::Down => app_state.treemap_move(Direction::Down),
        KeyCode::Enter => app_state.treemap_enter(),
        KeyCode::Backspace => app_state.treemap_up(),
        _ => {}
    }
}
