//! Drawing: the screen laid out top to bottom, the shared styles, and the
//! cursor placed once a frame is done.

use crate::app::{AppState, AttributeKind, AttributesForm, BranchList, Dialog, Drawn, FindFiles, PromptKind, Screen, Side, TextInput, TransferKind};
use crate::constants::*;
use crate::display::{palette, tab_width};
use crate::options::{Clock, DateFormat, IconStyle, OPTION_ROWS, Options, ScrollBarStyle, SortKey};
use crate::strip::{ARROW, Strip, StripHit};
use crate::utils::*;
use crate::viewer::ViewMode;
use chrono::Local;
use ratatui::{
    Terminal,
    backend::Backend,
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState},
};
use std::path::{Path, PathBuf};
use unicode_width::UnicodeWidthChar;

mod animation;
mod bars;
mod checksums;
mod dossier;
mod help;
mod minimap;
mod null_modem;
mod options_popup;
mod outrun;
mod panels;
mod popups;
mod screens;
mod scroll_bars;
mod share;
mod spans;
#[cfg(test)]
mod tests;
mod tree;

pub use self::help::*;
pub use self::tree::tree_prefix;
use self::{animation::*, bars::*, checksums::*, dossier::*, minimap::*, null_modem::*, options_popup::*, outrun::*, panels::*, popups::*, screens::*, scroll_bars::*, share::*, spans::*, tree::*};

// The styles used throughout rendering, from the current palette.
fn style_border() -> Style {
    Style::new().fg(palette().border)
}
fn style_title() -> Style {
    Style::new().fg(palette().title)
}
fn style_columns() -> Style {
    Style::new().fg(palette().columns)
}
fn style_file() -> Style {
    Style::new().fg(palette().file)
}
fn style_dir() -> Style {
    Style::new().fg(palette().directory)
}
fn style_dir_dark() -> Style {
    Style::new().fg(palette().directory_dark)
}
/// The style of a key, beside its action.
fn style_key() -> Style {
    style_columns().add_modifier(Modifier::BOLD)
}

/// Standalone key names, as the languages write them. Chords, F-keys and
/// letters are recognised by shape instead.
const KEY_NAMES: [&str; 27] = [
    "Tab",
    "Esc",
    "Échap",
    "Enter",
    "Entrée",
    "Intro",
    "Invio",
    "Space",
    "Espace",
    "Espacio",
    "Espaço",
    "Spacja",
    "Spazio",
    "Szóköz",
    "Leertaste",
    "Insert",
    "Delete",
    "Del",
    "Entf",
    "Supr",
    "Suppr",
    "Canc",
    "Ins",
    "Home",
    "End",
    "PgUp",
    "PgDn",
];

/// Whether a word is a key: a chord, containing `+` in any language (Ctrl+F,
/// Strg+F, +/-); one or more F-keys (F3/Shift+F3); a lone letter or sign (X,
/// `[N]`, =, *); or a key name.
fn is_key(word: &str) -> bool {
    let mut characters = word.chars();
    let (first, second) = (characters.next(), characters.next());
    word.contains('+') || (first == Some('F') && second.is_some_and(|c| c.is_ascii_digit())) || (second.is_none() && first.is_some_and(|c| c.is_ascii_uppercase() || "=*".contains(c))) || KEY_NAMES.contains(&word)
}

/// A row of key hints as popups give them, such as `Enter - Save` and `Esc -
/// Cancel` separated by two or more spaces. The key comes before the dash. A
/// part without a dash is a key only as far as its words look like keys - `Del
/// Delete`, `→ ← Copy` - and otherwise all words, like `Type to narrow`.
fn key_hints(text: &str) -> Line<'static> {
    let mut spans = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        // The part, and the spaces after it.
        let end = rest.find("  ").unwrap_or(rest.len());
        let gap = rest[end..].len() - rest[end..].trim_start_matches(' ').len();
        let part = &rest[..end];
        let key_len = match part.find(" - ") {
            Some(at) => at,
            None => {
                // Leading key-like words, with something after them.
                let mut taken = 0;
                for word in part.split_inclusive(' ') {
                    let bare = word.trim_end();
                    if !(is_key(bare) || (!bare.is_empty() && !bare.chars().any(char::is_alphanumeric))) {
                        break;
                    }
                    taken += word.len();
                }
                // All words key-like - `Del Delete` - and the last is the
                // action.
                let taken = if taken >= part.len() { part.trim_end().rfind(' ').unwrap_or(0) } else { taken };
                part[..taken].trim_end().len()
            }
        };
        let (key, what) = part.split_at(key_len);
        if !key.is_empty() {
            spans.push(Span::styled(key.to_string(), style_key()));
        }
        if !what.is_empty() {
            spans.push(Span::styled(what.to_string(), style_title()));
        }
        if gap > 0 {
            spans.push(Span::raw(rest[end..end + gap].to_string()));
        }
        rest = &rest[end + gap..];
    }
    Line::from(spans)
}

// A field being typed into, wherever it is: the colours of a panel rename, so
// every field reads the same and stands out. The cursor's cell carries a mark,
// for show_cursor to put the terminal cursor there - or, for Classic, to
// reverse it.
fn style_input() -> Style {
    Style::new().fg(palette().selected_foreground).bg(palette().rename_background).add_modifier(Modifier::BOLD)
}
fn style_input_cursor() -> Style {
    style_input().add_modifier(FIELD_CURSOR)
}

// The cursor's position, marked on its cell as drawn: a field's, and the
// editor's. Each field draws its text in its own place - centred in a popup,
// after a label, scrolled - and the mark finds the cell wherever it landed. Two
// otherwise unused modifiers, both removed before the frame reaches the
// terminal, where they would make text blink.
const FIELD_CURSOR: Modifier = Modifier::SLOW_BLINK;
const EDITOR_CURSOR: Modifier = Modifier::RAPID_BLINK;
fn style_selection() -> Style {
    Style::new().bg(palette().selected_background_inactive)
}
// A search's other matches. Marked instead of coloured, so it reads in every
// theme and leaves syntax colours alone.
fn style_match() -> Style {
    Style::new().add_modifier(Modifier::UNDERLINED | Modifier::BOLD)
}

/// Draw a frame. Drawing only reads the state: what it drew, and where, goes
/// into its own `Drawn`, taken from the state during drawing and returned after
/// for keys and mouse to read; and what it decided the state should become -
/// scrolls clamped, strips laid out - comes back as `Settled`, applied
/// afterwards.
pub fn render_ui<B: Backend>(terminal: &mut Terminal<B>, app_state: &mut AppState) {
    let mut drawn = std::mem::take(&mut app_state.drawn);
    // Update the cached clock.
    let current_time = match app_state.options.clock {
        Clock::Hours24 => Local::now().format(" %H:%M:%S ").to_string(),
        Clock::Hours12 => Local::now().format(" %I:%M:%S %p ").to_string(),
        Clock::Off => String::new(),
    };
    if drawn.cached_clock != current_time {
        drawn.cached_clock = current_time;
    }

    crate::display::set_classic_cursor(app_state.options.cursor == crate::options::CursorShape::Classic);
    crate::display::refresh_file_colors();
    let mut settled = Settled::default();
    let _ = terminal.draw(|f| {
        settled = draw_frame(f, app_state, &mut drawn);
        show_cursor(f, app_state);
    });
    app_state.drawn = drawn;
    settled.apply(app_state);
}

/// What a frame decided the state should become - a scroll clamped to the
/// now-known room. Drawing only reads the state; this is how its findings
/// return.
#[derive(Default)]
struct Settled {
    /// F1's list clamped to its room, so a grown screen does not leave the keys
    /// scrolling past the end.
    help_scroll: Option<usize>,
    /// The open popup's list - checksums, a sync plan or a multi-rename: the
    /// rows that fit, and its scroll clamped to them.
    popup_list: Option<(usize, usize)>,
    /// The diff's scroll, clamped so the last row stays at the bottom.
    diff_scroll: Option<usize>,
    /// The editor's vertical and horizontal scroll, keeping the cursor visible.
    editor_scroll: Option<(usize, usize)>,
    /// The drive and tab strips, left then right, as laid out: which items
    /// show, and where each was drawn.
    strips: Option<([Strip; 2], [Strip; 2])>,
}

impl Settled {
    fn apply(self, app_state: &mut AppState) {
        if let Some(scroll) = self.help_scroll {
            app_state.help_scroll = scroll;
        }
        let list = match &mut app_state.dialog {
            Some(Dialog::Checksums(view)) => Some((&mut view.room, &mut view.scroll)),
            Some(Dialog::Sync(plan)) => Some((&mut plan.room, &mut plan.scroll)),
            Some(Dialog::DirEdit(plan)) => Some((&mut plan.room, &mut plan.scroll)),
            Some(Dialog::Dossier(view)) => Some((&mut view.room, &mut view.scroll)),
            Some(Dialog::MultiRename(rename)) => Some((&mut rename.room, &mut rename.scroll)),
            _ => None,
        };
        if let (Some((room, scroll)), Some((to_room, to_scroll))) = (self.popup_list, list) {
            (*to_room, *to_scroll) = (room, scroll);
        }
        if let (Some(scroll), Screen::Diff(state)) = (self.diff_scroll, &mut app_state.screen) {
            state.scroll_offset = scroll;
        }
        if let (Some((down, across)), Screen::Editor(state)) = (self.editor_scroll, &mut app_state.screen) {
            (state.scroll_offset, state.horizontal_offset) = (down, across);
        }
        if let Some((drives, [left, right])) = self.strips {
            app_state.drive_strips = drives;
            (app_state.left.tabs.strip, app_state.right.tabs.strip) = (left, right);
        }
    }
}

/// Turbo's scanlines: every other row of `area` dimmed, as on a CRT.
fn scanlines(f: &mut ratatui::Frame<'_>, area: Rect) {
    let buffer = f.buffer_mut();
    for y in (area.top()..area.bottom()).skip(1).step_by(2) {
        for x in area.left()..area.right() {
            buffer[(x, y)].set_style(Style::new().add_modifier(Modifier::DIM));
        }
    }
}

/// The strokes of a light or rounded line character: up, down, left, right.
/// None for anything else - text, and scroll bar thumbs, drawn in other lines
/// and left alone.
fn strokes(symbol: &str) -> Option<[bool; 4]> {
    Some(match symbol {
        "─" => [false, false, true, true],
        "│" => [true, true, false, false],
        "┌" | "╭" => [false, true, false, true],
        "┐" | "╮" => [false, true, true, false],
        "└" | "╰" => [true, false, false, true],
        "┘" | "╯" => [true, false, true, false],
        "├" => [true, true, false, true],
        "┤" => [true, true, true, false],
        "┬" => [false, true, true, true],
        "┴" => [true, false, true, true],
        "┼" => [true, true, true, true],
        _ => return None,
    })
}

/// F11's Outer frame off: the line around the screen removed from `area`'s
/// outermost cells, whatever drew it. Only strokes along the edge go - an inner
/// line meeting the frame, as the path bar's `├` does, still runs out to the
/// side - and whatever is written on the frame (title, clock, F-keys) stays.
fn drop_outer_frame(f: &mut ratatui::Frame<'_>, area: Rect) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    let (left, right, top, bottom) = (area.left(), area.right() - 1, area.top(), area.bottom() - 1);
    let buffer = f.buffer_mut();
    let ring = (left..=right).flat_map(|x| [(x, top), (x, bottom)]).chain((top + 1..bottom).flat_map(|y| [(left, y), (right, y)]));
    for (x, y) in ring {
        let cell = &mut buffer[(x, y)];
        let Some([mut up, mut down, mut west, mut east]) = strokes(cell.symbol()) else {
            continue;
        };
        if x == left || x == right {
            (up, down) = (false, false);
        }
        if y == top || y == bottom {
            (west, east) = (false, false);
        }
        cell.set_symbol(if west || east {
            "─"
        } else if up || down {
            "│"
        } else {
            " "
        });
    }
}

/// Show the cursor where the frame marked it. A field's wins over the editor's,
/// since a prompt over the editor is where typing goes; and the editor's shows
/// only with nothing over it, since a question like Save changes? takes the
/// keys while the editor stays visible. For Classic, each marked cell is
/// reversed instead and the terminal cursor stays hidden - as under a running
/// job or an error, which take the keys.
fn show_cursor(f: &mut ratatui::Frame<'_>, app_state: &AppState) {
    let classic = app_state.options.cursor == crate::options::CursorShape::Classic;
    let buffer = f.buffer_mut();
    let (mut field, mut editor) = (None, None);
    for y in buffer.area.top()..buffer.area.bottom() {
        for x in buffer.area.left()..buffer.area.right() {
            let cell = &mut buffer[(x, y)];
            // Past the end of the text, the cell takes the colour of the next
            // one - the field's padding, or whatever the field ends against -
            // so the text does not look a character longer. Classic's block is
            // the cursor itself, and keeps the field's colour.
            if cell.modifier.contains(crate::app::PAST_END) {
                cell.modifier.remove(crate::app::PAST_END);
                if !classic && x + 1 < buffer.area.right() {
                    let after = buffer[(x + 1, y)].bg;
                    buffer[(x, y)].set_bg(after);
                }
            }
            // The last typed character, with the cursor past it: the terminal
            // cursor goes in the next cell, however wide this one is, on
            // whatever the field ends against.
            let cell = &mut buffer[(x, y)];
            if cell.modifier.contains(crate::app::CURSOR_AFTER) {
                cell.modifier.remove(crate::app::CURSOR_AFTER);
                let width = display_width(cell.symbol()).max(1) as u16;
                field.get_or_insert(ratatui::layout::Position::new((x + width).min(buffer.area.right() - 1), y));
            }
            let cell = &mut buffer[(x, y)];
            if cell.modifier.contains(FIELD_CURSOR) {
                cell.modifier.remove(FIELD_CURSOR);
                field.get_or_insert(ratatui::layout::Position::new(x, y));
                if classic {
                    cell.modifier.insert(Modifier::REVERSED);
                }
            }
            if cell.modifier.contains(EDITOR_CURSOR) {
                cell.modifier.remove(EDITOR_CURSOR);
                editor.get_or_insert(ratatui::layout::Position::new(x, y));
                if classic {
                    cell.set_fg(palette().selected_foreground).set_bg(palette().selected_background);
                }
            }
        }
    }
    if !classic
        && app_state.workers.job.is_none()
        && app_state.error.is_none()
        && let Some(position) = field.or(editor.filter(|_| app_state.dialog.is_none()))
    {
        f.set_cursor_position(position);
    }
}

/// The screen, top to bottom: top bar, path bar, panels (or viewer, editor,
/// diff), status bar and key bar. It places popups too, over the panels and no
/// taller.
fn screen_layout(area: Rect) -> std::rc::Rc<[Rect]> {
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(1), Constraint::Percentage(100), Constraint::Length(1), Constraint::Length(3)])
        .split(area)
}

fn draw_frame(f: &mut ratatui::Frame<'_>, app_state: &AppState, drawn: &mut Drawn) -> Settled {
    let mut settled = Settled::default();
    {
        let area = f.area();
        paint_background(f, area);

        // Guard against a terminal too small to render.
        if area.height < 10 || area.width < 30 {
            let msg = Paragraph::new(t!("Terminal too small")).alignment(Alignment::Center).style(style_title());
            let y = area.height / 2;
            if y < area.height {
                f.render_widget(msg, Rect::new(area.x, area.y + y, area.width, 1));
            }
            return settled;
        }

        // The POST screen takes the whole screen too, during startup.
        if let Some(post) = &app_state.post {
            render_post(f, area, post);
            return settled;
        }

        // The night drive takes the whole screen, drawn as Turbo draws when on;
        // the panels stay as they were, for the next key.
        if let Some(started) = app_state.night_drive {
            let turbo = crate::display::turbo();
            let frame = (started.elapsed().as_millis() / 100) as u64;
            let scene = night_drive_scene(area.width as usize, area.height as usize, frame, !turbo || blink_lit());
            f.render_widget(Paragraph::new(scene), area);
            if turbo {
                scanlines(f, area);
            }
            return settled;
        }

        let chunks_main = screen_layout(area);

        let (strips, remote_hit) = render_top_panel(f, chunks_main[0], app_state, drawn);
        settled.strips = Some(strips);
        drawn.remote_hit = remote_hit;
        let going_to = match &app_state.dialog {
            Some(Dialog::Prompt(PromptKind::GoTo, input)) => Some(input),
            _ => None,
        };
        drawn.branch_hits = render_path_bar(f, chunks_main[1], app_state, going_to);
        drawn.path_bar_area = chunks_main[1];
        // Only the viewer and editor have bars, and they put theirs back.
        drawn.scroll_bars.clear();
        drawn.minimap = None;
        match app_state.screen {
            Screen::Viewer(_) => {
                let (height, width, content_area, bars, minimap) = render_viewer(f, chunks_main[2], app_state);
                drawn.minimap = minimap;
                drawn.viewer_viewport_height = height;
                drawn.viewer_viewport_width = width;
                drawn.viewer_content_area = content_area;
                drawn.scroll_bars = bars;
            }
            Screen::Editor(_) => (drawn.editor_viewport_height, settled.editor_scroll) = render_editor(f, chunks_main[2], app_state, drawn),
            Screen::Diff(_) => {
                let (height, width, scroll, minimap) = render_diff(f, chunks_main[2], app_state);
                drawn.minimap = minimap;
                drawn.diff_viewport_height = height;
                drawn.diff_viewport_width = width;
                settled.diff_scroll = Some(scroll);
            }
            Screen::Treemap => drawn.treemap = render_treemap(f, chunks_main[2], app_state),
            Screen::Panels => {
                drawn.page_size = render_file_tables(f, chunks_main[2], app_state, drawn);
                if app_state.options.turbo {
                    scanlines(f, chunks_main[2]);
                }
            }
        }
        render_bottom_panel(f, chunks_main[3], app_state);
        if matches!(app_state.screen, Screen::Panels) {
            glow_active_panel(f, chunks_main[1].union(chunks_main[3]), app_state);
        }
        render_fkey_bar(f, chunks_main[4], app_state, drawn);
        render_detail(f, chunks_main[4].inner(Margin { vertical: 0, horizontal: 2 }), app_state);
        // Before the popups, which keep their own frames wherever they are.
        if !app_state.options.outer_frame {
            drop_outer_frame(f, area);
        }

        // The rename field, prompt and drive picker are drawn in place - in the
        // panel, status bar and drive strip - as is the replace question, under
        // its match.
        //
        // What lies under the popups, for a new one to wipe in over.
        let under_popups = app_state.options.animation.then(|| f.buffer_mut().clone());
        let mut find_files_page = None;
        let mut attribute_rows = Vec::new();
        let mut branch_rows = Vec::new();
        match &app_state.dialog {
            Some(Dialog::Help) => {
                let (room, rows) = render_help_popup(f, area, app_state.help_scroll, &app_state.scores);
                (drawn.help_room, drawn.help_rows) = (room, Some(rows));
                settled.help_scroll = Some(app_state.help_scroll.min(rows.saturating_sub(room)));
            }
            Some(Dialog::Options { editing }) => drawn.options_room = render_options_popup(f, area, app_state, editing.as_ref(), &mut drawn.options_first),
            Some(Dialog::Create { is_dir, input }) => render_create_popup(f, area, *is_dir, input),
            Some(Dialog::Delete { items, to_trash }) => render_delete_popup(f, area, items, *to_trash),
            Some(Dialog::Git { items, discarding }) => render_git_popup(f, area, items, *discarding),
            Some(Dialog::Revision(list)) => render_revision_popup(f, area, list),
            Some(Dialog::Transfer { sources, is_copy, input, join, .. }) => {
                let kind = match (is_copy, join) {
                    (true, true) => Destination::Join,
                    (true, false) => Destination::Copy,
                    (false, _) => Destination::Move,
                };
                render_destination_popup(f, area, sources, kind, input, None);
            }
            Some(Dialog::Symlink { sources, input, hard, .. }) => {
                let (kind, other) = if *hard { (Destination::HardLink, t!("Tab - Symlink")) } else { (Destination::Symlink, t!("Tab - Hard link")) };
                render_destination_popup(f, area, sources, kind, input, Some(other));
            }
            Some(Dialog::Extract { archive, input, .. }) => render_destination_popup(f, area, &[(archive.clone(), false)], Destination::Extract, input, None),
            Some(Dialog::Checksums(view)) => settled.popup_list = Some(render_checksums_popup(f, area, view)),
            Some(Dialog::DirEdit(plan)) => settled.popup_list = Some(render_dir_edit_popup(f, area, plan)),
            Some(Dialog::Dossier(view)) => settled.popup_list = Some(render_dossier_popup(f, area, view, app_state.options.date_format)),
            Some(Dialog::Sync(plan)) => settled.popup_list = Some(render_sync_popup(f, area, plan, app_state.options.date_format)),
            Some(Dialog::MultiRename(rename)) => settled.popup_list = Some(render_multi_rename_popup(f, area, rename)),
            Some(Dialog::Pack(form)) => render_pack_popup(f, area, form),
            Some(Dialog::Lock(form)) => render_lock_popup(f, area, form),
            Some(Dialog::Palette(view)) => render_palette_popup(f, area, view),
            Some(Dialog::LargeFile(large)) => render_large_file_popup(f, area, large),
            Some(Dialog::Password(ask)) => render_password_popup(f, area, &ask.archive, &ask.input, ask.wrong),
            Some(Dialog::SaveChanges { .. }) => render_editor_save_popup(f, area),
            Some(Dialog::DiskChanged { opened, now, .. }) => render_disk_changed_popup(f, area, app_state, *opened, *now),
            Some(Dialog::FindFiles(find)) => match find.as_ref() {
                FindFiles::Asking(form) => {
                    let start = &app_state.panel(app_state.active_side).dir;
                    render_find_files_form(f, area, start, form);
                }
                FindFiles::Found(search) => find_files_page = Some(render_find_files_results(f, area, search)),
            },
            Some(Dialog::Attributes(form)) => attribute_rows = render_attributes_popup(f, area, form),
            Some(Dialog::Branches(list)) => branch_rows = render_branches_popup(f, area, list),
            Some(Dialog::Bookmarks { list, index }) => render_bookmarks_popup(f, area, list, *index, &app_state.panel_dir(app_state.active_side)),
            Some(Dialog::Mixtapes(list)) => render_mixtapes_popup(f, area, &app_state.tapes, list),
            Some(Dialog::History(list)) => render_history_popup(f, area, list, &app_state.panel_dir(app_state.active_side)),
            Some(Dialog::UserMenu(menu)) => render_user_menu_popup(f, area, menu),
            Some(Dialog::OpenWith(menu)) => render_open_with_popup(f, area, menu),
            Some(Dialog::Share(view)) => render_share_popup(f, area, view),
            Some(Dialog::Receive(view)) => render_receive_popup(f, area, view),
            Some(Dialog::PhoneClipboard(view)) => render_phone_clipboard_popup(f, area, view),
            Some(Dialog::Remote) => {
                if let Some(view) = &app_state.remote {
                    render_remote_popup(f, area, view);
                }
            }
            Some(Dialog::NullModemListen(view)) => render_null_modem_listen(f, area, view),
            Some(Dialog::NullModemPick(view)) => render_null_modem_pick(f, area, view),
            Some(Dialog::Rename(_) | Dialog::Prompt(..) | Dialog::DrivePicker { .. } | Dialog::Replacing { .. }) | None => {}
        }
        if let Some(page) = find_files_page {
            drawn.find_files_page = page;
        }
        drawn.attribute_rows = attribute_rows;
        drawn.branch_rows = branch_rows;
        // Over everything: a job, which holds the keys while running, or an
        // error, which holds them until dismissed.
        if app_state.workers.job.is_some() {
            render_transfer_popup(f, area, app_state);
        } else if let Some(message) = &app_state.error {
            render_error_popup(f, area, message);
        }
        if let Some(before) = under_popups {
            wipe_popup(f, &before, app_state, &mut drawn.motion, std::time::Instant::now());
        }
    }
    settled
}

/// A path's last component, lossy where needed, with anything that would reach
/// the terminal removed.
fn shown_name(path: &std::path::Path) -> String {
    path.file_name().map(|name| printable_name(&name.to_string_lossy())).unwrap_or_default()
}

/// Fill an area with the theme's background, when F11 paints it. Cells drawn
/// over it keep it unless they set their own.
fn paint_background(f: &mut ratatui::Frame<'_>, area: Rect) {
    if let Some(background) = crate::display::background() {
        f.render_widget(Block::new().style(Style::new().bg(background)), area);
    }
}

/// Blank an area for a popup. Clear alone would revert to the terminal's
/// background, showing through a painted theme.
fn clear(f: &mut ratatui::Frame<'_>, area: Rect) {
    f.render_widget(Clear, area);
    paint_background(f, area);
}

/// A `width` x `height` area centred in `area`, shrunk to fit inside it.
fn centered(area: Rect, width: usize, height: usize) -> Rect {
    let width = width.min(area.width as usize) as u16;
    let height = height.min(area.height as usize) as u16;
    Rect::new(area.x + (area.width - width) / 2, area.y + (area.height - height) / 2, width, height)
}
