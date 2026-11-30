//! The mouse: clicks, drags and the wheel, routed to what is under them.

use super::*;

/// A press in the panels, for the next one to detect a double click.
#[derive(Clone, Copy)]
pub struct LastClick {
    at: Instant,
    position: (u16, u16),
}

/// Route the mouse to what is on top. Nothing behind a popup responds - not
/// clicks, and not the wheel, which could scroll a panel away from the dialog
/// asking about it. Alt+A's fields and the branch list's rows are the only
/// popup parts a click reaches. False to quit.
pub(super) fn mouse_to(app_state: &mut AppState, mouse_event: MouseEvent) -> bool {
    if !app_state.popup_is_open() {
        return handle_mouse(app_state, mouse_event);
    }
    if mouse_event.kind == MouseEventKind::Down(MouseButton::Left) && app_state.error.is_none() && app_state.workers.job.is_none() {
        match app_state.dialog {
            Some(Dialog::Attributes(_)) => app_state.attributes_click(mouse_event.column, mouse_event.row),
            Some(Dialog::Branches(_)) => app_state.click_branch(mouse_event.column, mouse_event.row),
            _ => {}
        }
    }
    // The wheel moves through F11's list like the arrows - not while a command
    // is being typed - and through F1's.
    if app_state.error.is_none() && app_state.workers.job.is_none() {
        let down = match mouse_event.kind {
            MouseEventKind::ScrollDown => Some(true),
            MouseEventKind::ScrollUp => Some(false),
            _ => None,
        };
        match (&app_state.dialog, down) {
            (Some(Dialog::Options { editing: None }), Some(down)) => app_state.options_move(down),
            (Some(Dialog::Help), Some(down)) => scroll_help(app_state, if down { 3 } else { -3 }),
            _ => {}
        }
    }
    true
}

/// False to quit, which clicking F10 on the key bar does.
pub(super) fn handle_mouse(app_state: &mut AppState, mouse_event: MouseEvent) -> bool {
    let (column, row) = (mouse_event.column, mouse_event.row);
    let (viewing, editing) = (app_state.is_viewing(), app_state.is_editing());
    // A click anywhere but on the path being edited closes Ctrl+L's field, as
    // one off the rename field does, then acts as a normal click.
    if mouse_event.kind == MouseEventKind::Down(MouseButton::Left) && matches!(app_state.dialog, Some(Dialog::Prompt(PromptKind::GoTo, _))) {
        let on = Side::left_if(column < app_state.drawn.table_areas[Side::Right].x);
        if !app_state.drawn.path_bar_area.contains(Position::new(column, row)) || on != app_state.active_side {
            app_state.dialog = None;
        }
    }
    // A click keeps the filter typed so far, then acts as a normal click: on
    // the other panel, the typing would otherwise narrow that one.
    if mouse_event.kind == MouseEventKind::Down(MouseButton::Left) && matches!(app_state.dialog, Some(Dialog::Prompt(PromptKind::Filter, _))) {
        app_state.dialog = None;
        app_state.filter_before.clear();
    }
    // A key bar label presses its key. Not under the rename field or a prompt,
    // which would take the key as theirs.
    if mouse_event.kind == MouseEventKind::Down(MouseButton::Left)
        && app_state.dialog.is_none()
        && let Some(&(_, key)) = app_state.drawn.fkey_hits.iter().find(|(cell, _)| cell.contains(Position::new(column, row)))
    {
        return handle_key(app_state, KeyEvent::new(KeyCode::F(key), KeyModifiers::NONE));
    }
    // The remote's mark beside the clock shows its code, like Alt+W - to stop
    // it, or for another phone. Not over anything holding the keys.
    if mouse_event.kind == MouseEventKind::Down(MouseButton::Left) && app_state.dialog.is_none() && app_state.error.is_none() && app_state.workers.job.is_none() && app_state.drawn.remote_hit.is_some_and(|cell| cell.contains(Position::new(column, row))) {
        app_state.open_remote();
        return true;
    }
    // On the space map, a click chooses a block, and one on the chosen block
    // enters it, like Enter.
    if matches!(app_state.screen, Screen::Treemap) {
        if mouse_event.kind == MouseEventKind::Down(MouseButton::Left)
            && let Some(at) = app_state.drawn.treemap.iter().position(|(_, rect)| rect.contains(Position::new(column, row)))
        {
            let cursor = app_state.panel(app_state.active_side).state.selected();
            if matches!(app_state.drawn.treemap[at].0, crate::treemap::Tile::Entry(index) if Some(index) == cursor) {
                app_state.treemap_enter();
            } else {
                app_state.treemap_choose(Some(at));
            }
        }
        return true;
    }
    // The minimap beside the viewer, editor or diff text takes clicks and drags
    // on it first.
    if (viewing || editing || matches!(app_state.screen, Screen::Diff(_))) && minimap_mouse(app_state, mouse_event.kind, column, row) {
        return true;
    }
    // Over the diff, the wheel scrolls it and nothing else responds: the panels
    // beneath would otherwise take the clicks.
    if matches!(app_state.screen, Screen::Diff(_)) {
        match mouse_event.kind {
            MouseEventKind::ScrollDown => app_state.diff_scroll(3, 0),
            MouseEventKind::ScrollUp => app_state.diff_scroll(-3, 0),
            MouseEventKind::ScrollRight => app_state.diff_scroll(0, 4),
            MouseEventKind::ScrollLeft => app_state.diff_scroll(0, -4),
            _ => {}
        }
        return true;
    }
    if (viewing || editing) && scroll_bar_mouse(app_state, mouse_event.kind, column, row) {
        return true;
    }
    // Over a panel showing its tree, the wheel scrolls it and a click only
    // activates it; the rows behind are not there to click.
    if !viewing
        && !editing
        && let Some(side) = Side::BOTH.into_iter().find(|&side| app_state.drawn.table_areas[side].contains(Position::new(column, row)))
        && app_state.panel(side).tree.is_some()
    {
        match mouse_event.kind {
            MouseEventKind::Down(MouseButton::Left) => tree_click(app_state, side, column, row),
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                app_state.active_side = side;
                app_state.tree_move(if mouse_event.kind == MouseEventKind::ScrollDown { 1 } else { -1 });
            }
            _ => {}
        }
        return true;
    }
    match mouse_event.kind {
        // A middle click closes the tab under it, as in a browser.
        MouseEventKind::Down(MouseButton::Middle) if !viewing && !editing => {
            if let Some((side, StripHit::Item(index))) = app_state.tab_at(column, row) {
                app_state.close_tab(side, index);
            }
        }
        // Left button only. The right has nothing to offer yet, and treated as
        // left it moved the cursor out from under a click meant for something
        // else.
        MouseEventKind::Down(MouseButton::Left) => {
            if editing {
                handle_editor_click(app_state, column, row, false);
            } else if viewing {
                // A picture is panned; anything else is selected.
                if app_state.viewer_shows_image() {
                    app_state.viewer_pan_start(column, row);
                } else {
                    handle_viewer_click(app_state, column, row, false);
                }
            } else {
                handle_mouse_click(app_state, column, row);
            }
        }
        // Dragging extends whatever the press started.
        MouseEventKind::Drag(MouseButton::Left) => {
            if editing {
                handle_editor_click(app_state, column, row, true);
            } else if viewing {
                if app_state.viewer_shows_image() {
                    app_state.viewer_pan_to(column, row);
                } else {
                    handle_viewer_click(app_state, column, row, true);
                }
            }
        }
        MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
            let down = mouse_event.kind == MouseEventKind::ScrollDown;
            if viewing {
                if down { app_state.viewer_scroll_down() } else { app_state.viewer_scroll_up() }
            } else if editing {
                if down { app_state.editor_scroll_down() } else { app_state.editor_scroll_up() }
            } else if let Some(side) = app_state.drive_strip_at(column, row) {
                // Over a drive or tab strip, the wheel scrolls it.
                app_state.scroll_drive_strip(side, down);
            } else if let Some(side) = app_state.tab_strip_at(column, row) {
                app_state.scroll_tab_strip(side, down);
            } else if down {
                move_cursor(app_state, |state, len| {
                    state.select(state.selected().map_or(Some(0), |i| Some((i + 1).min(len.saturating_sub(1)))));
                });
            } else {
                move_cursor(app_state, |state, _len| {
                    state.select(state.selected().map_or(Some(0), |i| Some(i.saturating_sub(1))));
                });
            }
        }
        MouseEventKind::ScrollLeft => {
            if viewing {
                app_state.viewer_scroll_left();
            } else if editing {
                app_state.editor_scroll_left();
            } else {
                app_state.active_side = Side::Left;
            }
        }
        MouseEventKind::ScrollRight => {
            if viewing {
                app_state.viewer_scroll_right();
            } else if editing {
                app_state.editor_scroll_right();
            } else {
                app_state.active_side = Side::Right;
            }
        }
        _ => {}
    }
    true
}

/// A click on a panel showing its tree: on a row, the cursor goes there (on its
/// mark, the directory opens or closes, and a second click is Enter); anywhere
/// else in the panel, it only becomes active.
fn tree_click(app_state: &mut AppState, side: Side, column: u16, row: u16) {
    let now = Instant::now();
    let double = app_state.last_click.is_some_and(|last| now.duration_since(last.at) < Duration::from_millis(500) && last.position == (column, row));
    app_state.last_click = Some(LastClick { at: now, position: (column, row) });
    app_state.active_side = side;
    let Some((area, start)) = app_state.drawn.tree_rows[side].filter(|(area, _)| area.contains(Position::new(column, row))) else {
        return;
    };
    let index = start + (row - area.y) as usize;
    let plain = app_state.options.icon_style == crate::options::IconStyle::Plain;
    let Some(tree_row) = app_state.panel(side).tree.as_ref().and_then(|tree| tree.rows.get(index)) else {
        return;
    };
    // The mark is the two cells before the name: itself and a space.
    let mark_at = area.x as usize + crate::utils::display_width(&crate::ui::tree_prefix(tree_row, plain)).saturating_sub(2);
    let on_mark = (mark_at..mark_at + 2).contains(&(column as usize));
    // A double click on the mark is two clicks on it, not Enter.
    app_state.tree_click(side, index, on_mark, double && !on_mark);
}

/// The left button on the minimap beside the viewer, editor or diff text:
/// pressed there, the view centres on the rows beneath and follows the pointer
/// until release - past the map's ends too. True when the event was the map's.
fn minimap_mouse(app_state: &mut AppState, kind: MouseEventKind, column: u16, row: u16) -> bool {
    let Some(map) = app_state.drawn.minimap else {
        app_state.map_drag = false;
        return false;
    };
    let follow = |app_state: &mut AppState| {
        let offset = map.offset_at(row);
        if app_state.is_editing() {
            app_state.editor_scroll_to(true, offset);
        } else if app_state.is_viewing() {
            app_state.viewer_scroll_to(true, offset);
        } else if let Screen::Diff(state) = &app_state.screen {
            let rows = offset as isize - state.scroll_offset as isize;
            app_state.diff_scroll(rows, 0);
        }
    };
    match kind {
        MouseEventKind::Down(MouseButton::Left) => {
            app_state.map_drag = map.contains(column, row);
            if app_state.map_drag {
                follow(app_state);
            }
            app_state.map_drag
        }
        MouseEventKind::Drag(MouseButton::Left) if app_state.map_drag => {
            follow(app_state);
            true
        }
        MouseEventKind::Up(MouseButton::Left) if app_state.map_drag => {
            app_state.map_drag = false;
            true
        }
        _ => false,
    }
}

/// The left button on the viewer or editor scroll bars: pressed on a thumb it
/// grabs it, and the thumb follows the pointer until release, wherever the
/// pointer goes, as in any window; pressed on the track beside it, it pages
/// that way. True when the event was the bars', going no further.
fn scroll_bar_mouse(app_state: &mut AppState, kind: MouseEventKind, column: u16, row: u16) -> bool {
    use crate::scroll_bar::BarPress;
    let scroll_to = |app_state: &mut AppState, vertical: bool, offset: usize| {
        if app_state.is_editing() {
            app_state.editor_scroll_to(vertical, offset);
        } else {
            app_state.viewer_scroll_to(vertical, offset);
        }
    };
    match kind {
        MouseEventKind::Down(MouseButton::Left) => {
            app_state.bar_drag = None;
            let Some((bar, press)) = app_state.drawn.scroll_bars.iter().find_map(|bar| bar.press(column, row).map(|press| (*bar, press))) else {
                return false;
            };
            match press {
                BarPress::Thumb(grab) => app_state.bar_drag = Some((bar, grab)),
                BarPress::Page { forward } => {
                    let crate::scroll_bar::Extent { offset, view, .. } = bar.extent;
                    scroll_to(app_state, bar.vertical, if forward { offset + view } else { offset.saturating_sub(view) });
                }
            }
            true
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            let Some((bar, grab)) = app_state.bar_drag else {
                return false;
            };
            scroll_to(app_state, bar.vertical, bar.drag_to(column, row, grab));
            true
        }
        MouseEventKind::Up(MouseButton::Left) => app_state.bar_drag.take().is_some(),
        _ => false,
    }
}

/// A click on the panels. Popups reject the event before this, and the caller
/// handles the viewer and editor; a second list of them here is what let a
/// transfer popup be clicked straight through.
fn handle_mouse_click(app_state: &mut AppState, column: u16, row: u16) {
    // Any click cancels a rename.
    if matches!(app_state.dialog, Some(Dialog::Rename(_))) {
        app_state.dialog = None;
    }

    // A drive icon moves that panel to the mount, like picking one with Alt+F1
    // or Alt+F2. Checked before the panels, since the strip sits above them and
    // a click there is never on a file. The arrows at its ends scroll it when
    // not all drives fit.
    if let Some((side, hit)) = app_state.drive_at(column, row) {
        match hit {
            StripHit::Item(index) => {
                if let Some(path) = app_state.mounts.get(index).map(|mount| mount.path.clone()) {
                    app_state.active_side = side;
                    app_state.open_dir(side, path, None);
                }
            }
            StripHit::Back => app_state.scroll_drive_strip(side, false),
            StripHit::Forward => app_state.scroll_drive_strip(side, true),
        }
        return;
    }

    // A tab shows it in that panel, which becomes active.
    if let Some((side, hit)) = app_state.tab_at(column, row) {
        match hit {
            StripHit::Item(index) => {
                app_state.active_side = side;
                app_state.select_tab(side, index);
            }
            StripHit::Back => app_state.scroll_tab_strip(side, false),
            StripHit::Forward => app_state.scroll_tab_strip(side, true),
        }
        return;
    }

    // A panel's git branch, after its path, lists the branches to switch to;
    // the panel becomes active. Checked before the path, which the branch is
    // drawn with.
    if let Some(side) = Side::BOTH.into_iter().find(|&side| app_state.drawn.branch_hits[side].is_some_and(|cell| cell.contains(Position::new(column, row)))) {
        if app_state.workers.job.is_none() && !app_state.panel_busy(side) {
            app_state.active_side = side;
            app_state.open_branches(side);
        }
        return;
    }

    // A panel's path, in the row above it, is edited in place as Ctrl+L does;
    // the panel becomes active. The two halves split where the right panel
    // starts.
    if app_state.drawn.path_bar_area.contains(Position::new(column, row)) {
        let side = Side::left_if(column < app_state.drawn.table_areas[Side::Right].x);
        let editing = matches!(app_state.dialog, Some(Dialog::Prompt(PromptKind::GoTo, _)));
        if app_state.workers.job.is_none() && !app_state.panel_busy(side) && !(editing && side == app_state.active_side) {
            app_state.active_side = side;
            app_state.open_go_to();
        }
        return;
    }

    // A double click is a second press in the same place within 500ms.
    let now = Instant::now();
    let is_double_click = app_state.last_click.is_some_and(|last| now.duration_since(last.at) < Duration::from_millis(500) && last.position == (column, row));
    app_state.last_click = Some(LastClick { at: now, position: (column, row) });

    // Hit-test the panels as last drawn, instead of rederiving their position
    // from the layout constants.
    let position = Position::new(column, row);
    let Some(clicked) = Side::BOTH.into_iter().find(|&side| app_state.drawn.table_areas[side].contains(position)) else {
        return;
    };
    let area = app_state.drawn.table_areas[clicked];
    // A click on a loading panel activates it, and does nothing to rows about
    // to be replaced.
    if app_state.panel_busy(clicked) {
        app_state.active_side = clicked;
        return;
    }

    // The table draws its header on its first row, and clicking a heading sorts
    // by it.
    if row <= area.y {
        if let Some(&(_, key)) = app_state.drawn.sort_headers.iter().find(|(cell, _)| cell.contains(position)) {
            app_state.sort_panels_by(key);
        }
        return;
    }
    let clicked_table_row = (row - area.y - 1) as usize;

    app_state.active_side = clicked;

    let children = &app_state.panel(clicked).children;
    let total = children.len();
    if total == 0 {
        return;
    }

    // The offset the panel was drawn with, not a second guess - and in the
    // brief view, the column clicked as well as the row.
    let actual_index = match app_state.drawn.brief[clicked as usize] {
        Some(grid) => match grid.entry_at(column, row) {
            Some(index) => index,
            None => return,
        },
        None => app_state.drawn.table_starts[clicked] + clicked_table_row,
    };

    // Select the row if in bounds.
    if actual_index < total {
        let state = &mut app_state.panel_mut(clicked).state;
        state.select(Some(actual_index));

        // Double click on a directory: enter it.
        if is_double_click {
            let children = &app_state.panel(clicked).children;
            if actual_index < children.len() {
                if children[actual_index].is_dir {
                    enter_directory_panel(app_state);
                } else {
                    let dir = &app_state.panel(clicked).dir;
                    let file_path = children[actual_index].path_in(dir);
                    open_file(app_state, file_path);
                }
            }
        }
    }
}

/// Viewer selection, in drawn columns of the line, so hex and text modes behave
/// the same.
fn handle_viewer_click(app_state: &mut AppState, column: u16, row: u16, extend: bool) {
    let area = app_state.drawn.viewer_content_area;
    if !area.contains(Position::new(column, row)) {
        return;
    }

    if let Screen::Viewer(state) = &mut app_state.screen
        && state.mode != crate::viewer::ViewMode::Audio
    {
        // Through the rows, so a click on a wrapped line lands in it.
        let position = state.position_at(state.scroll_offset + (row - area.y) as usize, (column - area.x) as usize);

        state.selection = match (extend, state.selection) {
            (true, Some((anchor, _))) => Some((anchor, position)),
            _ => Some((position, position)),
        };
    }
}

/// Place the cursor from a mouse position. `extend` is a drag, which keeps the
/// press's anchor so the selection grows.
fn handle_editor_click(app_state: &mut AppState, column: u16, row: u16, extend: bool) {
    // The content area as drawn, so border and gutter widths need not be
    // recomputed here.
    let area = app_state.drawn.editor_content_area;
    if !area.contains(Position::new(column, row)) {
        return;
    }

    let (per_line, digits) = (app_state.hex_per_line(), app_state.drawn.hex_offset_digits);
    if let Screen::Editor(state) = &mut app_state.screen
        && let Some(hex) = state.hex.as_deref_mut()
    {
        // The offset, then three columns a byte with the middle gap, then the
        // characters past " |".
        let line = state.scroll_offset + (row - area.y) as usize;
        let mut x = (column - area.x) as usize;
        let lead = if digits > 0 { digits + 2 } else { 0 };
        let gap = usize::from(digits > 0);
        let text_from = lead + per_line * 3 + gap + 2;
        let at = if x >= text_from {
            hex.in_text = true;
            (x - text_from).min(per_line - 1)
        } else if x >= lead {
            x -= lead;
            if gap > 0 && x >= per_line / 2 * 3 {
                x = x.saturating_sub(1);
            }
            hex.in_text = false;
            (x / 3).min(per_line - 1)
        } else {
            return;
        };
        hex.go_to(line * per_line + at);
        state.auto_scroll = true;
        return;
    }
    if let Screen::Editor(state) = &mut app_state.screen {
        let visual_row = (row - area.y) as usize;
        let target_line = (state.scroll_offset + visual_row).min(state.lines.len().saturating_sub(1));

        // Map the visual column back to a character index, past the horizontal
        // scroll, expanded tabs and wide characters' second columns.
        let visual_col = (column - area.x) as usize + state.horizontal_offset;
        let line = &state.lines[target_line];
        let mut char_col = 0;
        let mut current_visual = 0;
        for character in line.chars() {
            if current_visual >= visual_col {
                break;
            }
            current_visual += crate::utils::char_display_width(character);
            char_col += 1;
        }

        state.cursor_line = target_line;
        state.cursor_col = char_col;
        state.auto_scroll = true;
        if !extend {
            // A press anchors here; the selection stays empty until a drag
            // moves the cursor, since an anchor at the cursor selects nothing.
            state.selection_anchor = Some((target_line, char_col));
        }
    }
}
