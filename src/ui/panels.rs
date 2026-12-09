//! The two panels and what sits above them: the top bar, drive and tab strips,
//! path bar, file tables, and F12's preview.

use super::*;
use crate::app::BriefGrid;
use ratatui::style::Color;

/// The columns beside Name. Name is never dropped, so it is not listed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Column {
    Ext,
    Size,
    Modified,
    Attributes,
    /// The `columns` file commands' output.
    Info,
}

/// Highest priority first: as a panel narrows they drop from the end.
const OPTIONAL_COLUMNS: [Column; 5] = [Column::Ext, Column::Size, Column::Modified, Column::Attributes, Column::Info];

/// Below this a filename is no longer readable, so the next column goes.
const MIN_NAME_WIDTH: u16 = 12;

impl Column {
    fn title(self) -> &'static str {
        match self {
            Column::Ext => t!("Ext"),
            Column::Size => t!("Size"),
            Column::Modified => t!("Modified"),
            Column::Attributes => t!("Attributes"),
            Column::Info => t!("Info"),
        }
    }

    /// What clicking its heading sorts by. Attributes are not a key.
    fn sort_key(self) -> Option<SortKey> {
        match self {
            Column::Ext => Some(SortKey::Extension),
            Column::Size => Some(SortKey::Size),
            Column::Modified => Some(SortKey::Modified),
            Column::Attributes => None,
            Column::Info => Some(SortKey::Info),
        }
    }

    /// Wide enough for its content and for its title plus arrow - which may be
    /// wider in another language.
    fn width(self, options: &Options) -> u16 {
        let titled = display_width(self.title()) as u16 + if self.sort_key().is_some() { 2 } else { 0 };
        let held = match self {
            Column::Ext => 5,
            Column::Size => 8,
            Column::Modified => match options.date_format {
                DateFormat::Short => 14,
                DateFormat::Iso => 16,
                // "29 days ago", the longest relative date.
                DateFormat::Relative => 11,
            },
            Column::Attributes => 10,
            // "1920x1080", "3 weeks ago", "128 pages" - longer is cut.
            Column::Info => 12,
        };
        held.max(titled)
    }

    fn enabled(self, options: &Options) -> bool {
        match self {
            Column::Ext => options.column_ext,
            Column::Size => options.column_size,
            Column::Modified => options.column_modified,
            Column::Attributes => options.column_attributes,
            Column::Info => options.column_info,
        }
    }
}

/// The optional columns a panel this wide can hold, of those F11 enables. Each
/// costs its width plus the separator and spacing around it; the rest goes to
/// Name.
fn visible_columns(options: &Options, panel_width: u16) -> Vec<Column> {
    let mut used = 3; // icon plus the gap after it
    let mut columns = Vec::with_capacity(OPTIONAL_COLUMNS.len());
    for column in OPTIONAL_COLUMNS.into_iter().filter(|column| column.enabled(options)) {
        let next = used + column.width(options) + 3;
        if panel_width.saturating_sub(next) < MIN_NAME_WIDTH {
            break;
        }
        used = next;
        columns.push(column);
    }
    columns
}

/// The Name column's remaining width. It is a Fill(1), getting whatever the
/// icon, other columns, spacing and left border leave. The rename box needs it
/// to keep its cursor visible; `visible_columns` counts the same three columns
/// per entry.
fn name_width(options: &Options, panel_width: u16) -> u16 {
    let mut used = 3; // icon plus the gap after it
    for column in visible_columns(options, panel_width) {
        used += column.width(options) + 3;
    }
    panel_width.saturating_sub(used + 1) // the panel's left border
}

/// The left / separator / right split shared by every full-width row, so all
/// rows aligned with the panels compute their columns the same way.
fn panel_split(area: Rect) -> std::rc::Rc<[Rect]> {
    Layout::default().direction(Direction::Horizontal).constraints([Constraint::Percentage(50), Constraint::Length(1), Constraint::Percentage(50)]).split(area)
}

/// F11's glow over the panels drawn in `area` - from the path bar above down to
/// the status bar below: the active panel's borders brightened, the other panel
/// dimmed a shade. Not a preview in the other's place, which is there to be
/// read.
pub(super) fn glow_active_panel(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState) {
    if !app_state.options.focus_glow || area.height < 3 {
        return;
    }
    let halves = panel_split(area);
    let (left, separator, right) = (halves[0].x, halves[1].x, halves[2].right().saturating_sub(1));
    let (top, bottom) = (area.top(), area.bottom() - 1);
    let (from, to, other) = if app_state.active_side.is_left() {
        (left, separator, (separator + 1, right))
    } else {
        (separator, right, (left + 1, separator))
    };
    let buffer = f.buffer_mut();

    // Only the lines: the path and counts on them keep their colours.
    let lit = Style::new().fg(palette().title).add_modifier(Modifier::BOLD).remove_modifier(Modifier::DIM);
    let edges = (from..=to).flat_map(|x| [(x, top), (x, bottom)]).chain((top + 1..bottom).flat_map(|y| [(from, y), (to, y)]));
    for (x, y) in edges {
        let cell = &mut buffer[(x, y)];
        if cell.symbol().chars().next().is_some_and(|c| ('\u{2500}'..='\u{257F}').contains(&c)) {
            cell.set_style(lit);
        }
    }

    if app_state.preview.is_some() {
        return;
    }
    let behind = crate::display::background().unwrap_or(palette().background);
    for y in top + 1..bottom {
        for x in other.0..other.1 {
            let cell = &mut buffer[(x, y)];
            // A terminal colour - named or numbered in the colors file - cannot
            // be mixed: the terminal dims it.
            match cell.fg {
                Color::Reset => {
                    cell.set_fg(blend(palette().file, behind, 0.45));
                }
                Color::Rgb(..) => {
                    let fg = cell.fg;
                    cell.set_fg(blend(fg, behind, 0.45));
                }
                _ => cell.modifier.insert(Modifier::DIM),
            }
            if !matches!(cell.bg, Color::Reset) && cell.bg != behind {
                let bg = cell.bg;
                cell.set_bg(blend(bg, behind, 0.3));
            }
        }
    }
}

fn mount_icon(kind: crate::fs_ops::MountKind, style: IconStyle) -> &'static str {
    use crate::fs_ops::MountKind;
    if style == IconStyle::Plain {
        return match kind {
            MountKind::Home => "~",
            MountKind::Disk => "D",
            MountKind::Ssd => "S",
            MountKind::Hdd => "H",
            MountKind::Boot => "B",
            MountKind::Temp => "T",
            MountKind::Removable => "U",
            MountKind::Network => "N",
            MountKind::Cloud => "C",
            MountKind::Optical => "O",
        };
    }
    match kind {
        MountKind::Home => ICON_HOME,
        MountKind::Disk => ICON_DRIVE,
        MountKind::Ssd => ICON_SSD,
        MountKind::Hdd => ICON_HDD,
        MountKind::Boot => ICON_BOOT,
        MountKind::Temp => ICON_TEMP,
        MountKind::Removable => ICON_REMOVABLE,
        MountKind::Network => ICON_NETWORK,
        MountKind::Cloud => ICON_CLOUD,
        MountKind::Optical => ICON_OPTICAL,
    }
}

/// The mark after an encrypted drive's name: a lock, or with plain icons `*`.
fn lock_icon(style: IconStyle) -> &'static str {
    if style == IconStyle::Plain { "*" } else { ICON_LOCK }
}

/// The names the drive strip gives its mounts: each mount point's own name,
/// and where two share one - /mnt/data and /media/data - its parent's before
/// it, mnt/data.
fn drive_names(mounts: &[crate::fs_ops::Mount]) -> Vec<String> {
    mounts
        .iter()
        .map(|mount| {
            let shared = mounts.iter().filter(|other| other.label == mount.label).count() > 1;
            let parent = mount.path.parent().and_then(Path::file_name).filter(|_| shared);
            let name = match parent {
                Some(parent) => format!("{}/{}", parent.to_string_lossy(), mount.label),
                None => mount.label.clone(),
            };
            printable_name(&name)
        })
        .collect()
}

/// A name cut to `most` columns, its end given up for `…` - or to one, its
/// first letter, as a drive letter.
pub(super) fn cut_name(name: &str, most: usize) -> String {
    if display_width(name) <= most {
        return name.to_string();
    }
    if most <= 1 {
        return name.chars().next().map(String::from).unwrap_or_default();
    }
    let mut width = 0;
    let kept: String = name
        .chars()
        .take_while(|&character| {
            width += UnicodeWidthChar::width(character).unwrap_or(0);
            width < most
        })
        .collect();
    format!("{kept}…")
}

/// The mark beside a row in Alt+Shift+G's ghost hunt: a ghost, or with plain
/// icons a wisp of one.
fn ghost_icon(style: IconStyle) -> &'static str {
    if style == IconStyle::Plain { "~" } else { ICON_GHOST }
}

/// The mark beside a row in Alt+Shift+I's impostor hunt: a mask, or with plain
/// icons a question mark.
fn impostor_icon(style: IconStyle) -> &'static str {
    if style == IconStyle::Plain { "?" } else { ICON_IMPOSTOR }
}

/// How the mark of an impostor stands out from its name: in the amber of a
/// nearly full drive, a warning in every theme.
fn impostor_style(selected: bool) -> Style {
    Style::default().fg(if selected { palette().selected_marker } else { crate::display::drive_led_colors().1 })
}

/// A file row's icon cell. Plain marks directories as MC does and leaves
/// files blank; brackets and colours already tell them apart.
fn row_icon(is_dir: bool, style: IconStyle) -> &'static str {
    match (style, is_dir) {
        (IconStyle::Plain, true) => "/",
        (IconStyle::Plain, false) => " ",
        (_, true) => ICON_FOLDER,
        (_, false) => ICON_FILE,
    }
}

pub(super) fn logo_icon(style: IconStyle) -> &'static str {
    if style == IconStyle::Plain { "84" } else { ICON_LOGO }
}

/// Lay out a strip of `items` across `area`, recording in `strip` where each is
/// drawn - measured from the drawn text, so a click lands exactly where it
/// looks.
///
/// When they do not all fit, as many as fit show, with `<` and `>` at ends that
/// have more - clicked, or under the wheel, they scroll a page. The window
/// follows `focus`, so keys reach every item without them.
fn lay_strip(strip: &mut Strip, area: Rect, items: Vec<Span<'static>>, focus: Option<usize>) -> Vec<Span<'static>> {
    let widths: Vec<usize> = items.iter().map(|item| display_width(&item.content)).collect();
    let room = area.width as usize;
    let fits = Strip::fits(&widths, room);
    let count = items.len();
    strip.area = area;
    strip.place(widths, room, focus);
    let (first, visible) = (strip.first, strip.visible);

    let mut spans = Vec::with_capacity(visible + 2);
    let mut slots = Vec::with_capacity(visible + 2);
    let mut hits = Vec::with_capacity(visible + 2);
    let mut column;
    if fits {
        spans.push(Span::raw(" "));
        column = 1; // past the space the strip opens with
    } else {
        // The arrows reserve their columns either way, so items stay put as
        // they come and go.
        let back = first > 0;
        spans.push(Span::styled(if back { " <" } else { "  " }, style_dir_dark()));
        if back {
            slots.push((0, ARROW as u16));
            hits.push(StripHit::Back);
        }
        column = ARROW as u16;
    }

    for (index, item) in items.into_iter().enumerate().skip(first).take(visible) {
        let width = display_width(&item.content) as u16;
        slots.push((column, width));
        hits.push(StripHit::Item(index));
        column += width;
        spans.push(item);
    }

    if !fits {
        let forward = first + visible < count;
        spans.push(Span::styled(if forward { "> " } else { "  " }, style_dir_dark()));
        if forward {
            slots.push((column, ARROW as u16));
            hits.push(StripHit::Forward);
        }
    }

    strip.slots = slots;
    strip.hits = hits;
    spans
}

/// One panel's drive icons: its mount in a colour block, and while choosing,
/// the candidate highlighted and named. When they do not all fit, the window
/// follows the candidate while choosing, else the panel's drive. Returns the
/// laid-out strip, for the state to keep after the frame.
pub(super) fn drive_strip(app_state: &AppState, side: Side, area: Rect) -> (Line<'static>, Strip) {
    let current = app_state.current_mount(side);
    let picking = match app_state.dialog {
        Some(Dialog::DrivePicker { side: picking, index }) if picking == side => Some(index),
        _ => None,
    };

    let icon_style = app_state.options.icon_style;
    let spill = if icon_style.is_wide() { " " } else { "" };
    let names = drive_names(&app_state.mounts);
    let focus = picking.or(current);

    // A colour block marks this panel's mount, and a brighter one the
    // candidate while choosing - drawn like a panel's cursor row, with its
    // foreground and pair of backgrounds. A drive nearly full has its icon in
    // amber, outside the block. Nerd Font glyphs count as one cell but most
    // fonts draw them across two, so there each icon gets a blank cell to
    // spill into - otherwise it sits half a cell right of centre. Mono fonts
    // and plain letters fit in one.
    let style_of = |index: usize| {
        if Some(index) == picking {
            Style::new().fg(palette().selected_foreground).bg(palette().selected_background)
        } else if Some(index) == current {
            Style::new().fg(palette().selected_foreground).bg(palette().selected_background_inactive)
        } else if app_state.mounts[index].full {
            Style::new().fg(crate::display::drive_led_colors().1)
        } else {
            style_dir_dark()
        }
    };
    // Each slot its icon and name, the names cut to `most` columns; None for
    // icons alone.
    let slots = |most: Option<usize>| -> Vec<Span<'static>> {
        app_state
            .mounts
            .iter()
            .enumerate()
            .map(|(index, mount)| {
                let icon = mount_icon(mount.kind, icon_style);
                let text = match most {
                    Some(most) => {
                        let lock = if mount.encrypted { format!(" {}{spill}", lock_icon(icon_style)) } else { String::new() };
                        format!(" {icon}{spill} {}{lock} ", cut_name(&names[index], most))
                    }
                    None => format!("  {icon}  {spill}"),
                };
                Span::styled(text, style_of(index))
            })
            .collect()
    };
    let width_of = |items: &[Span<'static>]| items.iter().map(|item| display_width(&item.content)).collect::<Vec<_>>();
    let room = area.width as usize;

    // The names whole where they fit; else all cut to one length, as long as
    // fits beside the focused drive's name in full; else icons alone, with
    // that name after them, as before.
    let longest = names.iter().map(|name| display_width(name)).max().unwrap_or(0);
    let focused_name = focus.and_then(|index| names.get(index)).map(|name| format!(" {name}")).unwrap_or_default();
    let whole = slots(Some(longest));
    let (items, named) = if Strip::fits(&width_of(&whole), room) {
        (whole, false)
    } else {
        let beside = room.saturating_sub(display_width(&focused_name));
        let cut = (1..longest).rev().map(|most| slots(Some(most))).find(|items| Strip::fits(&width_of(items), beside));
        match cut {
            Some(items) => (items, true),
            None => (slots(None), true),
        }
    };

    let mut strip = app_state.drive_strips[side].clone();
    let mut spans = lay_strip(&mut strip, area, items, focus);
    if named && !focused_name.is_empty() {
        spans.push(Span::styled(focused_name, style_columns()));
    }
    (Line::from(spans), strip)
}

/// A tab is named after its directory, shortened so a few fit side by side; the
/// path bar below shows the full one.
pub(super) fn tab_label(dir: &Path) -> String {
    const LONGEST: usize = 16;
    let name = dir.file_name().map_or_else(|| dir.display().to_string(), |name| name.to_string_lossy().into_owned());
    let name = printable_name(&name);
    if display_width(&name) <= LONGEST {
        return name;
    }
    let mut width = 0;
    let kept: String = name
        .chars()
        .take_while(|&character| {
            width += UnicodeWidthChar::width(character).unwrap_or(0);
            width < LONGEST
        })
        .collect();
    format!("{kept}…")
}

/// One panel's tab row, under its drives. The shown tab sits in a colour block,
/// brighter in the active panel, as for drives. Returns the laid-out strip, as
/// `drive_strip` does.
pub(super) fn tab_strip(app_state: &AppState, side: Side, area: Rect) -> (Line<'static>, Strip) {
    let (dirs, active) = app_state.tab_dirs(side);
    let panel_active = app_state.active_side == side;
    let items = dirs
        .iter()
        .enumerate()
        .map(|(index, dir)| {
            let style = if index != active {
                style_dir_dark()
            } else if panel_active {
                Style::new().fg(palette().selected_foreground).bg(palette().selected_background)
            } else {
                Style::new().fg(palette().selected_foreground).bg(palette().selected_background_inactive)
            };
            Span::styled(format!(" {} ", tab_label(dir)), style)
        })
        .collect();

    let mut strip = app_state.panel(side).tabs.strip.clone();
    let line = Line::from(lay_strip(&mut strip, area, items, Some(active)));
    (line, strip)
}

/// The drive light as drawn: a dot, dark in the border colour, lit green, or
/// amber while a question waits.
pub(super) fn drive_led_span(led: crate::app::DriveLed) -> Span<'static> {
    let (lit, waiting) = crate::display::drive_led_colors();
    let color = match led {
        crate::app::DriveLed::Dark => crate::display::palette().border,
        crate::app::DriveLed::Lit => lit,
        crate::app::DriveLed::Waiting => waiting,
    };
    Span::styled(" ● ", Style::new().fg(color))
}

/// Returns the drive and tab strips as laid out, left then right, for the state
/// to keep after the frame - and where the remote's mark was drawn, for clicks.
pub(super) fn render_top_panel(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState, drawn: &Drawn) -> (([Strip; 2], [Strip; 2]), Option<Rect>) {
    let cached_clock = drawn.cached_clock.as_str();
    let logo = Span::styled(format!(" {} ", logo_icon(app_state.options.icon_style)), style_title());
    let title = Span::styled(format!(" {} v{} ", TITLE, VERSION), style_title());
    let clock = Span::styled(cached_clock, style_title());
    // Alt+W's remote, running with its code hidden: shown beside the clock, so
    // a phone-drivable screen never looks unattended.
    let remote = app_state.remote.as_ref().map(|_| Span::styled(format!(" {} ", tc!("phone", "Remote")), style_title().add_modifier(Modifier::REVERSED)));
    let remote_width = remote.as_ref().map_or(0, |remote| display_width(&remote.content)) as u16;
    // F11's drive light, between the mark and the clock.
    let led = app_state.drive_led(std::time::Instant::now()).map(drive_led_span);
    let led_width = led.as_ref().map_or(0, |led| display_width(&led.content));
    let clock_width = display_width(&clock.content) + remote_width as usize + led_width;
    // The clock's line is right-aligned against the corner: the mark starts it.
    let remote_hit = remote.as_ref().map(|_| Rect::new(area.right().saturating_sub(1 + clock_width as u16).max(area.x), area.y, remote_width, 1).intersection(area));
    // User and host, beside the logo - reversed for root, worth noticing before
    // a delete. Left out where it would run into the title.
    let (user_at_host, root) = &app_state.user_at_host;
    let user_style = if *root { style_title().add_modifier(Modifier::REVERSED) } else { style_title() };
    let user = Span::styled(format!(" {} ", printable_name(user_at_host)), user_style);
    // Its own title, so the border runs between it and the logo as between the
    // F-keys.
    let left_width = display_width(&logo.content) + 1 + display_width(&user.content);
    let fits = left_width.max(clock_width) * 2 + display_width(&title.content) + 4 <= area.width as usize;

    let mut block_top = Block::default().title_top(Line::from(logo).left_aligned());
    if fits {
        block_top = block_top.title_top(Line::from(user).left_aligned());
    }
    let block_top = block_top
        .title_top(Line::from(title).centered())
        .title_top(Line::from(remote.into_iter().chain(led).chain([clock]).collect::<Vec<_>>()).right_aligned())
        .borders(Borders::LEFT | Borders::TOP | Borders::RIGHT)
        .border_type(crate::display::border_type())
        .border_style(style_border());

    let inner = block_top.inner(area);
    f.render_widget(block_top, area);

    // Each strip gives its real geometry to the mouse handler, as the panels
    // do. One not drawn this frame has nothing to click.
    let unplaced = |strip: &Strip| {
        let mut strip = strip.clone();
        strip.area = Rect::default();
        strip
    };
    let mut drives = app_state.drive_strips.each_ref().map(unplaced);
    let mut tabs = [unplaced(&app_state.left.tabs.strip), unplaced(&app_state.right.tabs.strip)];

    if inner.height > 0 && !app_state.mounts.is_empty() {
        let halves = panel_split(Rect { height: 1, ..inner });
        for (side, half) in [(Side::Left, halves[0]), (Side::Right, halves[2])] {
            let (line, strip) = drive_strip(app_state, side, half);
            f.render_widget(Paragraph::new(line), half);
            drives[side] = strip;
        }
    }
    // The tabs take the row under the drives.
    if inner.height > 1 {
        let halves = panel_split(Rect { y: inner.y + 1, height: 1, ..inner });
        for (side, half) in [(Side::Left, halves[0]), (Side::Right, halves[2])] {
            let (line, strip) = tab_strip(app_state, side, half);
            f.render_widget(Paragraph::new(line), half);
            tabs[side] = strip;
        }
    }
    ((drives, tabs), remote_hit)
}

/// Each panel's directory, on the line above them. Ctrl+L edits the active one
/// in place: `going_to` is the typed text.
///
/// After each path, its directory's git branch, while the path keeps enough
/// room to read; the branch is dropped first. Returns where each side's branch
/// was drawn, left then right, for clicks.
pub(super) fn render_path_bar(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState, going_to: Option<&TextInput>) -> [Option<Rect>; 2] {
    let total_width = area.width;
    let active_side = app_state.active_side;
    let length_left = ((total_width as usize).saturating_sub(3)) / 2;
    let length_right = ((total_width as usize).saturating_sub(2)) / 2;
    // With fewer columns than this for the path, the branch is left out.
    const PATH_ROOM: usize = 12;

    let (color_left, color_right) = if active_side.is_left() { (style_dir(), style_dir_dark()) } else { (style_dir_dark(), style_dir()) };
    let branch_label = |branch: &Option<String>| {
        branch.as_ref().map(|branch| match app_state.options.icon_style {
            IconStyle::Plain => format!(" git:{} ", printable_name(branch)),
            _ => format!(" {ICON_BRANCH} {} ", printable_name(branch)),
        })
    };
    // One side's path, padded and followed by the border up to the line's next
    // part. With which span is the branch, if any.
    let side = |dir: &std::path::Path, filter: Option<String>, branch: Option<String>, length: usize, style: Style, editing: Option<&TextInput>, end: &'static str| -> (Vec<Span<'static>>, Option<usize>) {
        let mut spans = vec![Span::styled(" ", style)];
        // The filter, then the branch, each after a dash. The filter first:
        // what is hidden matters more than where.
        let filter = filter.filter(|label| editing.is_none() && length.saturating_sub(8 + display_width(label) + 1) >= PATH_ROOM);
        let filter_width = filter.as_ref().map_or(0, |label| display_width(label) + 1);
        let branch = branch.filter(|label| editing.is_none() && length.saturating_sub(8 + filter_width + display_width(label) + 1) >= PATH_ROOM);
        let branch_width = branch.as_ref().map_or(0, |label| display_width(label) + 1);
        match editing {
            // As wide as the side allows, the cursor kept visible.
            Some(input) => spans.extend(input.cursor_spans_within(length.saturating_sub(7), style_input(), style_input_cursor())),
            None => spans.push(Span::styled(limit_path_string(dir, length.saturating_sub(8 + filter_width + branch_width)), style)),
        }
        spans.push(Span::styled(" ", style));
        if let Some(label) = filter {
            spans.push(Span::styled("─", style_border()));
            spans.push(Span::styled(label, style_title()));
        }
        let mut label_at = None;
        if let Some(label) = branch {
            spans.push(Span::styled("─", style_border()));
            label_at = Some(spans.len());
            spans.push(Span::styled(label, style_columns()));
        }
        let used: usize = spans.iter().map(|span| display_width(&span.content)).sum();
        spans.push(Span::styled(format!("{}{end}", "─".repeat(length.saturating_sub(used + 3))), style_border()));
        (spans, label_at)
    };

    let mut border_line = vec![Span::styled("├──", style_border())];
    let mut branches = [None, None];
    // How the panel is narrowed or widened: Ctrl+B's flat list, Ctrl+S's
    // pattern - kept short, since a long one would push the path off the line.
    let filter_label = |side: Side| {
        let parts: Vec<String> = [
            app_state.flat(side).map(|flat| if flat.feed.is_some() { t!("found") } else { t!("flat") }.to_string()),
            app_state.filter(side).map(|filter| t!("filter: {pattern}", pattern = tail_of(&filter.text, 24))),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| format!(" {} ", parts.join(", ")))
    };
    let sides = [
        (&app_state.left.dir, filter_label(Side::Left), &app_state.left.branch, length_left, color_left, going_to.filter(|_| active_side.is_left()), "─┬──"),
        (&app_state.right.dir, filter_label(Side::Right), &app_state.right.branch, length_right, color_right, going_to.filter(|_| !active_side.is_left()), "─┤"),
    ];
    for (branch, (dir, filter, label, length, style, editing, end)) in branches.iter_mut().zip(sides) {
        let (spans, label_at) = side(dir, filter, branch_label(label), length, style, editing, end);
        if let Some(label_at) = label_at {
            // Measured from what is drawn before it, as for strips.
            let before: usize = border_line.iter().chain(&spans[..label_at]).map(|span| display_width(&span.content)).sum();
            let width = display_width(&spans[label_at].content);
            *branch = Some(Rect::new(area.x + before as u16, area.y, width as u16, 1).intersection(area));
        }
        border_line.extend(spans);
    }

    f.render_widget(Paragraph::new(Line::from(border_line)), area);
    branches
}

pub(super) fn render_file_tables(f: &mut ratatui::Frame<'_>, chunk: Rect, app_state: &AppState, drawn: &mut Drawn) -> u16 {
    let chunks = panel_split(chunk);

    let columns = visible_columns(&app_state.options, chunks[0].width);
    let mut widths = vec![Constraint::Length(2), Constraint::Fill(1)];
    for column in &columns {
        widths.push(Constraint::Length(1));
        widths.push(Constraint::Length(column.width(&app_state.options)));
    }

    let renaming = matches!(app_state.dialog, Some(Dialog::Rename(_)));
    let table_style = |active: bool| {
        Style::default()
            .bg(if active {
                if renaming { palette().rename_background } else { palette().selected_background }
            } else {
                palette().selected_background_inactive
            })
            .fg(palette().selected_foreground)
            .add_modifier(Modifier::BOLD)
    };

    // Viewport height (minus 1 for the header row).
    let viewport_height = chunks[0].height.saturating_sub(1) as usize;

    let header = make_header_row(&columns, &app_state.options);
    let field = name_width(&app_state.options, chunks[0].width);
    let now = std::time::Instant::now();

    let block_left = Block::default().borders(Borders::LEFT).border_type(crate::display::border_type()).border_style(style_border());
    let block_right = Block::default().borders(Borders::RIGHT).border_type(crate::display::border_type()).border_style(style_border());
    // Where each heading lands, laid out as the table lays out columns, for
    // click-to-sort. Not under the preview, which covers one panel.
    drawn.sort_headers.clear();
    let mut offsets = [0; 2];
    for (area, block, side) in [(chunks[0], block_left, Side::Left), (chunks[2], block_right, Side::Right)] {
        let inner = block.inner(area);
        let cursor_style = table_style(app_state.active_side == side);
        let covered = app_state.preview.is_some() && side != app_state.active_side;
        // Alt+F12's brief view: names alone, in columns. Not over the tree,
        // which draws its own rows.
        if app_state.options.brief[side as usize] && app_state.panel(side).tree.is_none() {
            f.render_widget(block, area);
            let grid = brief_layout(inner, app_state, side, drawn.brief[side as usize]);
            let moving = brief_motion(app_state, side, &grid, &mut drawn.motion, now);
            draw_brief(f, inner, &grid, app_state, side, moving.own_cursor().then_some(cursor_style));
            draw_brief_space_map(f, &grid, app_state, side);
            animate_brief(f, app_state, side, &grid, &moving, cursor_style, now);
            if !covered {
                drawn.sort_headers.push((Rect { height: 1, ..inner }, SortKey::Name));
            }
            offsets[side as usize] = grid.start;
            drawn.brief[side as usize] = Some(grid);
        } else {
            if !covered {
                let cells = Layout::horizontal(widths.clone()).spacing(1).split(Rect { height: 1, ..inner });
                // The icon and Name both sort by name; then a spacer and a
                // column each.
                let name = cells[0].union(cells[1]);
                drawn.sort_headers.push((name, SortKey::Name));
                for (index, column) in columns.iter().enumerate() {
                    if let Some(key) = column.sort_key() {
                        drawn.sort_headers.push((cells[3 + 2 * index], key));
                    }
                }
            }
            let (rows, offset) = build_viewport_rows(app_state, side, viewport_height, &columns, field);
            let moving = panel_motion(app_state, side, offset, rows.len(), &mut drawn.motion, now);
            let mut state_view = TableState::default();
            state_view.select(app_state.panel(side).state.selected().map(|s| s.saturating_sub(offset)).filter(|_| moving.table_cursor()));
            let entries = rows.len() as u16;
            let table = Table::new(rows, widths.clone()).block(block).header(header.clone()).row_highlight_style(cursor_style).column_spacing(1);
            f.render_stateful_widget(table, area, &mut state_view);
            draw_full_height_lines(f, inner, entries, &widths, app_state);
            draw_space_map(f, inner, app_state, side, offset);
            drawn.tree_rows[side] = draw_tree(f, inner, app_state, side);
            animate_panel(f, inner, app_state, side, &moving, cursor_style, now);
            offsets[side as usize] = offset;
            drawn.brief[side as usize] = None;
        }
        if side == Side::Left {
            // Cache the separator string by height.
            let separator_height = chunks[0].height;
            if drawn.cached_separator_height != separator_height {
                drawn.cached_separator_height = separator_height;
                drawn.cached_separator = "│\n".repeat(separator_height.saturating_sub(1) as usize) + "│";
            }
            let separator_vertical = Paragraph::new(Text::raw(&drawn.cached_separator)).style(style_border());
            f.render_widget(separator_vertical, chunks[1]);
        }
    }

    // The preview takes over the panel without the cursor.
    if let Some(preview) = &app_state.preview {
        let area = if app_state.active_side.is_left() { chunks[2] } else { chunks[0] };
        render_preview(f, area, preview, !app_state.active_side);
    }

    // Give the real geometry to the mouse handlers.
    drawn.table_areas = [chunks[0], chunks[2]];
    drawn.table_starts = offsets;

    chunks[0].height
}

/// The narrowest a brief view's column gets: an icon and a dozen letters of a
/// name.
const BRIEF_MIN_WIDTH: u16 = 16;

/// The most columns a brief view splits into, however wide the panel.
const BRIEF_MOST_COLUMNS: u16 = 8;

/// The brief view's layout in `area` - the panel inside its border, heading
/// first - for `total` entries with the cursor on `selected`, most names at
/// most `widest` columns: as many columns as fit names that long, filled top to
/// bottom then left to right. It starts where it was last drawn, from
/// `previous`, and scrolls only as far as brings the cursor's column into
/// view.
pub(super) fn brief_grid(area: Rect, total: usize, selected: usize, widest: usize, previous: usize) -> BriefGrid {
    let entries = Rect {
        y: area.y.saturating_add(1),
        height: area.height.saturating_sub(1),
        ..area
    };
    // The icon, a space and the name, brackets included - but two columns
    // at least where they fit, the longer names cut.
    let half = area.width.div_ceil(2).saturating_sub(1).max(BRIEF_MIN_WIDTH);
    let wanted = u16::try_from(widest + 5).unwrap_or(u16::MAX).clamp(BRIEF_MIN_WIDTH, half);
    let columns = ((area.width + 1) / wanted.saturating_add(1)).clamp(1, BRIEF_MOST_COLUMNS);
    let column_width = ((area.width + 1) / columns).saturating_sub(1);
    let rows = usize::from(entries.height).max(1);
    let columns = usize::from(columns);
    let all_columns = total.div_ceil(rows);
    let cursor = selected / rows;
    let first = (previous / rows).clamp(cursor.saturating_sub(columns - 1), cursor).min(all_columns.saturating_sub(columns));
    BriefGrid {
        area: entries,
        rows,
        columns,
        column_width,
        start: first * rows,
    }
}

/// `text` in at most `room` columns: whole if it fits, else its start and its
/// end around an ellipsis - where names in one directory most often differ.
pub(super) fn cut_middle(text: &str, room: usize) -> String {
    if display_width(text) <= room {
        return text.to_string();
    }
    if room < 3 {
        return cut_to_width(text, room);
    }
    let tail_room = (room - 1) / 2;
    let head = cut_to_width(text, room - 1 - tail_room);
    let mut tail: Vec<char> = Vec::new();
    let mut used = 0;
    for character in text.chars().rev() {
        used += char_display_width(character);
        if used > tail_room {
            break;
        }
        tail.push(character);
    }
    format!("{head}…{}", tail.into_iter().rev().collect::<String>())
}

/// `side`'s brief view laid out in `inner`, for its entries and cursor,
/// scrolled on from `previous`, its last.
fn brief_layout(inner: Rect, app_state: &AppState, side: Side, previous: Option<BriefGrid>) -> BriefGrid {
    let panel = app_state.panel(side);
    let selected = panel.state.selected().unwrap_or(0);
    // Wide enough for nine names in ten, so one long name does not take a
    // column each. By bytes, cheap however long the listing: as wide as the
    // name or wider.
    let mut lengths: Vec<usize> = panel.children.iter().map(|child| child.name_full.len()).collect();
    let widest = if lengths.is_empty() {
        0
    } else {
        let at = (lengths.len() * 9 / 10).min(lengths.len() - 1);
        *lengths.select_nth_unstable(at).1
    };
    brief_grid(inner, panel.children.len(), selected, widest, previous.map_or(0, |grid| grid.start))
}

/// Alt+Shift+Enter's space map in the brief view: each entry's bar across its
/// own cell, in proportion to its size against the largest - not on the
/// cursor's, whose colour is the cursor.
fn draw_brief_space_map(f: &mut ratatui::Frame<'_>, grid: &BriefGrid, app_state: &AppState, side: Side) {
    let Some(map) = app_state.space_map(side) else {
        return;
    };
    let panel = app_state.panel(side);
    let cursor = panel.state.selected();
    let bar = Style::default().bg(crate::display::space_bar());
    for slot in 0..grid.shown(panel.children.len()) {
        let index = grid.start + slot;
        if Some(index) == cursor {
            continue;
        }
        let cell = grid.cell(slot);
        let cells = map.bar(index, cell.width);
        if cells > 0 {
            f.buffer_mut().set_style(Rect { width: cells, ..cell }, bar);
        }
    }
}

/// Alt+F12's brief view of `side` in `inner`, laid out as `grid`: each entry
/// its icon and name, coloured as in the full view, in columns with lines
/// between; the cursor's cell in `cursor` - None while the animation slides
/// it - or the rename field there.
fn draw_brief(f: &mut ratatui::Frame<'_>, inner: Rect, grid: &BriefGrid, app_state: &AppState, side: Side, cursor: Option<Style>) {
    let panel = app_state.panel(side);
    let selected = panel.state.selected().unwrap_or(0);
    let width = grid.column_width;
    let arrow = if app_state.options.sort_descending { " ↓" } else { " ↑" };
    let heading = if app_state.options.sort_key == SortKey::Name { format!("{}{arrow}", t!("Name")) } else { t!("Name").to_string() };
    let rename_input = match &app_state.dialog {
        Some(Dialog::Rename(input)) if app_state.active_side == side => Some(input),
        _ => None,
    };
    let git = app_state.git_status(side);
    let ghosts = app_state.flat(side).is_some_and(|flat| flat.kind == crate::app::FeedKind::Ghosts);
    let impostors = app_state.flat(side).is_some_and(|flat| flat.kind == crate::app::FeedKind::Impostors);
    let icon_style = app_state.options.icon_style;

    for across in 0..grid.columns {
        let x = inner.x + across as u16 * (width + 1);
        let column = Rect { x, width, ..grid.area };
        // Over the names, past the icons.
        let heading_at = Rect {
            x: x + 3.min(width),
            y: inner.y,
            width: width.saturating_sub(3),
            height: 1.min(inner.height),
        };
        f.render_widget(Paragraph::new(Span::styled(cut_to_width(&heading, usize::from(heading_at.width)), style_columns())), heading_at);
        // The line after each column but the last, the panel's full height.
        if across + 1 < grid.columns {
            let buffer = f.buffer_mut();
            for y in inner.top()..inner.bottom() {
                buffer[(x + width, y)].set_symbol("│").set_style(style_border());
            }
        }
        for down in 0..grid.rows.min(usize::from(column.height)) {
            let index = grid.start + across * grid.rows + down;
            let Some(child) = panel.children.get(index) else {
                break;
            };
            let cell = Rect { y: column.y + down as u16, height: 1, ..column };
            let is_selected = panel.selected.contains(&child.name_os);
            let icon = match (ghosts, impostors) {
                _ if child.is_parent() => row_icon(child.is_dir, icon_style),
                (true, _) => ghost_icon(icon_style),
                (_, true) => impostor_icon(icon_style),
                _ => row_icon(child.is_dir, icon_style),
            };
            let (file_color, modifiers) = if child.is_dir { (palette().directory, Modifier::empty()) } else { crate::display::file_style(child.leaf(), &child.extension) };
            let text_color = if is_selected { palette().selected_marker } else { file_color };
            let mut text_style = Style::default().fg(text_color).add_modifier(modifiers);
            if ghosts && !child.is_parent() {
                text_style = text_style.add_modifier(Modifier::DIM);
            }
            let bracket_style = if is_selected { Style::default().fg(palette().selected_marker) } else { Style::default().fg(palette().directory_bracket) };
            let (prefix, suffix) = if child.is_dir && app_state.options.dir_brackets { ("[", "]") } else { ("", "") };
            // The icon in two cells and a space, as in the full view, and a
            // space kept before the line.
            let room = usize::from(width).saturating_sub(4 + prefix.len() + suffix.len());

            // Deleted for good: the cell bursting, in place of its name.
            if let Some(explosion) = app_state.explosion.as_ref().filter(|explosion| explosion.side == side && explosion.names.contains(&child.name_os)) {
                let colours = [palette().selected_marker, palette().rename_background, palette().directory];
                let (progress, frame) = (explosion.progress(), explosion.started.elapsed().as_millis() as u64 / 100);
                let spans: Vec<Span<'static>> = crate::app::blast(usize::from(width), progress, index as u64 * 16, frame)
                    .into_iter()
                    .map(|(glyph, colour)| Span::styled(glyph.to_string(), Style::default().fg(colours[usize::from(colour)])))
                    .collect();
                f.render_widget(Paragraph::new(Line::from(spans)), cell);
                continue;
            }

            let icon_style = if impostors && !child.is_parent() { impostor_style(is_selected) } else { text_style };
            let mut spans = vec![Span::styled(icon, icon_style)];
            let icon_width = display_width(icon);
            spans.push(Span::raw(" ".repeat(3usize.saturating_sub(icon_width))));
            spans.push(Span::styled(prefix, bracket_style));
            let under_cursor = index == selected;
            match rename_input.filter(|_| under_cursor) {
                Some(input) => spans.extend(input.cursor_spans_within(room, text_style, text_style.add_modifier(FIELD_CURSOR))),
                None => {
                    let mark = git.and_then(|git| git.mark(&child.name_os, child.is_dir)).map(git_mark);
                    let name = printable_name(&child.name_full);
                    match mark {
                        // The mark at the cell's far end, the name cut to
                        // leave it a space.
                        Some((letter, color)) => {
                            let name = cut_middle(&name, room.saturating_sub(2));
                            let used = display_width(&name);
                            spans.push(Span::styled(name, text_style));
                            spans.push(Span::styled(suffix, bracket_style));
                            spans.push(Span::raw(" ".repeat(room.saturating_sub(used + 1))));
                            spans.push(Span::styled(letter, Style::default().fg(color).add_modifier(Modifier::BOLD)));
                        }
                        None => {
                            spans.push(Span::styled(cut_middle(&name, room), text_style));
                            spans.push(Span::styled(suffix, bracket_style));
                        }
                    }
                }
            }
            if rename_input.is_some_and(|_| under_cursor) {
                spans.push(Span::styled(suffix, bracket_style));
            }
            f.render_widget(Paragraph::new(Line::from(spans)), cell);
            if let Some(cursor) = cursor.filter(|_| under_cursor) {
                f.buffer_mut().set_style(cell, cursor);
            }
        }
    }
}

/// F11's full-height column lines: each column separator continued through the
/// heading and the empty rows below the last entry, to the panel's bottom -
/// laid out as the table lays out columns. The `entries` rows under the heading
/// are left as drawn.
fn draw_full_height_lines(f: &mut ratatui::Frame<'_>, inner: Rect, entries: u16, widths: &[Constraint], app_state: &AppState) {
    if !app_state.options.full_height_lines || inner.height == 0 {
        return;
    }
    let cells = Layout::horizontal(widths.to_vec()).spacing(1).split(Rect { height: 1, ..inner });
    let style = style_border();
    let buffer = f.buffer_mut();
    // The icon and Name, then a line and a column each.
    for line in cells.iter().skip(2).step_by(2).filter(|cell| cell.width > 0) {
        let below = inner.top().saturating_add(1).saturating_add(entries);
        for y in std::iter::once(inner.top()).chain(below..inner.bottom()) {
            buffer[(line.x, y)].set_symbol("│").set_style(style);
        }
    }
}

/// Alt+F10's tree, over the table just drawn in `inner`, when the panel shows
/// it.
fn draw_tree(f: &mut ratatui::Frame<'_>, inner: Rect, app_state: &AppState, side: Side) -> Option<(Rect, usize)> {
    let panel = app_state.panel(side);
    let tree = panel.tree.as_ref()?;
    Some(render_tree(f, inner, tree, app_state.active_side == side, &panel.dir, app_state.options.icon_style == IconStyle::Plain))
}

/// Alt+Shift+Enter's space map, behind the rows just drawn in `inner` (the
/// table inside its border, heading first). Each entry's bar runs from the left
/// in proportion to its size against the largest, text untouched on top. Not on
/// the cursor row, whose colour is the cursor; the lines below the panels give
/// its share instead.
fn draw_space_map(f: &mut ratatui::Frame<'_>, inner: Rect, app_state: &AppState, side: Side, offset: usize) {
    let Some(map) = app_state.space_map(side) else {
        return;
    };
    let cursor = app_state.panel(side).state.selected();
    let bar = Style::default().bg(crate::display::space_bar());
    for row in 1..inner.height {
        let index = offset + row as usize - 1;
        if Some(index) == cursor {
            continue;
        }
        let cells = map.bar(index, inner.width);
        if cells > 0 {
            f.buffer_mut().set_style(Rect::new(inner.x, inner.y + row, cells, 1), bar);
        }
    }
}

/// Build only the rows visible in the viewport; returns (rows, start_offset).
fn build_viewport_rows(app_state: &AppState, side: Side, viewport_height: usize, columns: &[Column], name_width: u16) -> (Vec<Row<'static>>, usize) {
    let children = &app_state.panel(side).children;
    let state = &app_state.panel(side).state;
    let selected_set = &app_state.panel(side).selected;
    let current_dir = &app_state.panel(side).dir;
    let selected = state.selected().unwrap_or(0);
    let total = children.len();

    if total == 0 {
        return (Vec::new(), 0);
    }

    // Viewport window centred on the selection.
    let half_view = viewport_height / 2;
    let start = if selected <= half_view {
        0
    } else if selected + half_view >= total {
        total.saturating_sub(viewport_height)
    } else {
        selected.saturating_sub(half_view)
    };
    let end = (start + viewport_height).min(total);

    let rename_input = match &app_state.dialog {
        Some(Dialog::Rename(input)) if app_state.active_side == side => Some(input),
        _ => None,
    };
    let is_renaming_current_side = rename_input.is_some();
    let border_cell = Cell::from(Span::styled("│", style_border()));

    let mut rows = Vec::with_capacity(end - start);
    // One moment for all rows, so relative dates agree.
    let now = std::time::SystemTime::now();
    let date_format = app_state.options.date_format;
    // Name leaves the extension to its own column. Without that column (off, or
    // dropped in a narrow panel) it shows the full name, or Cargo.lock and
    // Cargo.toml would read the same.
    let has_ext_column = columns.contains(&Column::Ext);
    let git = app_state.git_status(side);
    // A ghost hunt's rows are drawn faded, each with a ghost.
    let ghosts = app_state.flat(side).is_some_and(|flat| flat.kind == crate::app::FeedKind::Ghosts);
    // An impostor hunt's, each with a mask.
    let impostors = app_state.flat(side).is_some_and(|flat| flat.kind == crate::app::FeedKind::Impostors);

    for (index, child) in children.iter().enumerate().take(end).skip(start) {
        let is_renaming_current_item = is_renaming_current_side && (index == selected);
        let is_selected = selected_set.contains(&child.name_os);

        // Keep the icon, change its colour if selected.
        let icon = if ghosts && !child.is_parent() {
            ghost_icon(app_state.options.icon_style)
        } else if impostors && !child.is_parent() {
            impostor_icon(app_state.options.icon_style)
        } else {
            row_icon(child.is_dir, app_state.options.icon_style)
        };
        // A directory keeps its own colour, whatever its name ends in.
        let (file_color, modifiers) = if child.is_dir { (palette().directory, Modifier::empty()) } else { crate::display::file_style(child.leaf(), &child.extension) };
        let text_color = if is_selected { palette().selected_marker } else { file_color };
        let text_style = if ghosts && !child.is_parent() {
            Style::default().fg(text_color).add_modifier(modifiers | Modifier::DIM)
        } else {
            Style::default().fg(text_color).add_modifier(modifiers)
        };

        let (dir_prefix, dir_suffix) = if child.is_dir && app_state.options.dir_brackets { ("[", "]") } else { ("", "") };

        let bracket_style = if is_selected { Style::default().fg(palette().selected_marker) } else { Style::default().fg(palette().directory_bracket) };

        let (name_cell, extension) = if is_renaming_current_item {
            // The mark survives Table's row_highlight_style, which adds to a
            // cell's modifiers instead of replacing them.
            let cursor_style = text_style.add_modifier(FIELD_CURSOR);
            // A directory's brackets sit in the same column.
            let field = name_width as usize - (dir_prefix.len() + dir_suffix.len()).min(name_width as usize);
            let mut spans = vec![Span::styled(dir_prefix, bracket_style)];
            if let Some(input) = rename_input {
                spans.extend(input.cursor_spans_within(field, text_style, cursor_style));
            }
            spans.push(Span::styled(dir_suffix, bracket_style));
            (Cell::from(Line::from(spans)), String::new())
        } else {
            let mut name = printable_name(if has_ext_column { &child.name } else { &child.name_full });
            let mark = git.and_then(|git| git.mark(&child.name_os, child.is_dir)).map(git_mark);
            // The mark at the column's far end, a space before it, the name
            // shortened to fit both when needed.
            let mut trailing = Vec::new();
            if let Some((letter, color)) = mark {
                let room = (name_width as usize).saturating_sub(dir_prefix.len() + dir_suffix.len() + 2);
                name = cut_to_width(&name, room);
                let used = dir_prefix.len() + display_width(&name) + dir_suffix.len();
                trailing.push(Span::raw(" ".repeat((name_width as usize).saturating_sub(used + 1))));
                trailing.push(Span::styled(letter, Style::default().fg(color).add_modifier(Modifier::BOLD)));
            }
            let mut spans = vec![Span::styled(dir_prefix, bracket_style), Span::styled(name, text_style), Span::styled(dir_suffix, bracket_style)];
            spans.extend(trailing);
            (Cell::from(Line::from(spans)), printable_name(&child.extension))
        };

        // Size: for directories, the computed size if available.
        let size = if child.is_dir && !child.is_parent() {
            let path = child.path_in(current_dir);
            // Still counting, or queued: the size so far, marked as partial -
            // ahead of an older size, which the running count is updating.
            if let Some(so_far) = app_state.dir_size_so_far(&path) {
                if so_far == 0 { "…".to_string() } else { format!("{}…", format_size(so_far)) }
            } else if let Some(&calculated_size) = app_state.dir_sizes.get(&path) {
                format_size(calculated_size)
            } else {
                child.size.clone()
            }
        } else {
            child.size.clone()
        };

        // Deleted for good: the whole row bursting, in place of its content.
        if let Some(explosion) = app_state.explosion.as_ref().filter(|explosion| explosion.side == side && explosion.names.contains(&child.name_os)) {
            let colours = [palette().selected_marker, palette().rename_background, palette().directory];
            let (progress, frame) = (explosion.progress(), explosion.started.elapsed().as_millis() as u64 / 100);
            let burst = |width: usize, seed: u64| {
                let spans: Vec<Span<'static>> = crate::app::blast(width, progress, seed, frame)
                    .into_iter()
                    .map(|(glyph, colour)| Span::styled(glyph.to_string(), Style::default().fg(colours[usize::from(colour)])))
                    .collect();
                Cell::from(Line::from(spans))
            };
            let seed = index as u64 * 16;
            let mut cells = vec![burst(2, seed), burst(name_width as usize, seed + 1)];
            for (at, column) in columns.iter().enumerate() {
                cells.push(border_cell.clone());
                cells.push(burst(column.width(&app_state.options) as usize, seed + 2 + at as u64));
            }
            rows.push(Row::new(cells));
            continue;
        }

        let icon_cell_style = if impostors && !child.is_parent() { impostor_style(is_selected) } else { text_style };
        let mut cells = vec![Cell::from(Span::styled(icon, icon_cell_style)), name_cell];
        for column in columns {
            let value = match column {
                Column::Ext => extension.clone(),
                Column::Size => size.clone(),
                Column::Modified => child.modified_at.map(|time| format_modified(time, date_format, now)).unwrap_or_default(),
                Column::Attributes => child.attributes.clone(),
                Column::Info => app_state.panel(side).info.values.get(&child.name_os).map(|value| printable_name(value)).unwrap_or_default(),
            };
            cells.push(border_cell.clone());
            cells.push(Cell::from(Span::styled(value, text_style)));
        }
        rows.push(Row::new(cells));
    }

    (rows, start)
}

/// How each git mark is drawn after an entry's name.
fn git_mark(mark: crate::git::Mark) -> (&'static str, ratatui::style::Color) {
    use crate::git::Mark;
    match mark {
        Mark::Modified => ("M", palette().title),
        Mark::Staged => ("S", palette().columns),
        Mark::Untracked => ("?", palette().directory),
        Mark::Ignored => ("!", palette().directory_dark),
        Mark::Conflict => ("U", palette().rename_background),
    }
}

/// `text` at most `room` columns, cut from the end.
fn cut_to_width(text: &str, room: usize) -> String {
    let mut used = 0;
    text.chars()
        .take_while(|&character| {
            used += char_display_width(character);
            used <= room
        })
        .collect()
}

fn render_preview(f: &mut ratatui::Frame<'_>, area: Rect, preview: &crate::app::PreviewState, side: Side) {
    let block = Block::default()
        .borders(if side.is_left() { Borders::LEFT } else { Borders::RIGHT })
        .border_type(crate::display::border_type())
        .border_style(style_border());
    let inner = block.inner(area);

    clear(f, area);
    f.render_widget(block, area);
    if inner.height == 0 {
        return;
    }

    let room = inner.height as usize - 1;
    let body = if preview.bytes.is_empty() {
        preview.lines.iter().take(room).map(|line| line.replace('\t', &" ".repeat(tab_width()))).collect()
    } else {
        hex_preview(&preview.bytes, inner.width, room)
    };

    let mut lines = vec![Line::from(Span::styled(format!(" {}", printable_name(&preview.label)), style_columns()))];
    lines.extend(body.into_iter().map(|line| Line::from(Span::styled(format!(" {line}"), style_file()))));

    f.render_widget(Paragraph::new(lines), inner);
}

/// The hexdump layouts the preview falls back through, widest first: sixteen
/// bytes a row as in the viewer, then eight, then eight without an offset (by
/// then a third of the row), and finally four, fitting the narrowest panel fm84
/// draws.
///
/// Four offset digits throughout, where the viewer uses eight: a preview reads
/// PREVIEW_HEX_BYTES and stops, so the other four would always be zeros, and
/// dropping them lets a 160-column terminal show all sixteen bytes.
const PREVIEW_HEX_LAYOUTS: [(usize, usize); 4] = [(16, 4), (8, 4), (8, 0), (4, 0)];

// Valid only while a preview reads little enough for a four-digit offset.
const _: () = assert!(crate::constants::PREVIEW_HEX_BYTES <= 0xffff);

/// A binary file's head as a hexdump, in the widest layout the pane fits. Laid
/// out here, not where the bytes were read, since a pane can resize without the
/// cursor moving, and cursor movement is what regathers a preview.
pub(super) fn hex_preview(bytes: &[u8], width: u16, rows: usize) -> Vec<String> {
    // Every preview line starts with a space.
    let room = width.saturating_sub(1) as usize;
    let (per_line, digits) = PREVIEW_HEX_LAYOUTS
        .into_iter()
        .find(|&(per_line, digits)| crate::viewer::hex_row_width(per_line, digits) <= room)
        .unwrap_or(PREVIEW_HEX_LAYOUTS[PREVIEW_HEX_LAYOUTS.len() - 1]);

    bytes.chunks(per_line).take(rows).enumerate().map(|(index, chunk)| crate::viewer::hex_row(index * per_line, chunk, per_line, digits)).collect()
}

/// The headings, the sorted one marked with its direction. Every column is wide
/// enough for its title and the arrow.
fn make_header_row(columns: &[Column], options: &Options) -> Row<'static> {
    let arrow = if options.sort_descending { " ↓" } else { " ↑" };
    let heading = |title: &str, key: Option<SortKey>| {
        let title = if key == Some(options.sort_key) { format!("{title}{arrow}") } else { title.to_string() };
        Cell::from(Span::styled(title, style_columns()))
    };
    let mut cells = vec![Cell::from(Span::styled("", style_columns())), heading(t!("Name"), Some(SortKey::Name))];
    for column in columns {
        cells.push(Cell::from(Span::styled("", style_columns())));
        cells.push(heading(column.title(), column.sort_key()));
    }
    Row::new(cells)
}
