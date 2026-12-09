//! The bottom bars: status bar, its prompts, detail lines and F-key labels.

use super::*;

/// The bar's segments, separated by the border, dropped from the end when they
/// do not fit. From `hints_from` on they are key hints, key first, drawn as
/// popups draw keys.
fn render_segmented_status_bar(f: &mut ratatui::Frame<'_>, area: Rect, segments: &[&str], hints_from: usize) {
    let mut spans = Vec::new();
    spans.push(Span::styled("├─", style_border()));
    let mut used = 3usize; // "├─" (2) + "┤" (1)

    for (i, &seg) in segments.iter().enumerate() {
        let padded = format!(" {} ", seg);
        let needed = display_width(&padded) + usize::from(i > 0);
        // Drop trailing segments that do not fit instead of clipping one
        // mid-word and losing the closing corner. The first always stays.
        if i > 0 && used + needed > area.width as usize {
            break;
        }
        if i > 0 {
            spans.push(Span::styled("─", style_border()));
        }
        used += needed;
        match seg.split_once(' ') {
            Some((key, what)) if i >= hints_from => spans.extend([Span::styled(" ", style_title()), Span::styled(key.to_string(), style_key()), Span::styled(format!(" {what} "), style_title())]),
            _ => spans.push(Span::styled(padded, style_title())),
        }
    }

    let fill = (area.width as usize).saturating_sub(used);
    spans.push(Span::styled("─".repeat(fill), style_border()));
    spans.push(Span::styled("┤", style_border()));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Who last changed a line, cut to fit beside the rest: a long subject would
/// push everything after it off.
fn cut_blame(blame: &str) -> String {
    const MOST: usize = 48;
    if display_width(blame) <= MOST {
        return blame.to_string();
    }
    let mut used = 0;
    let mut cut: String = blame
        .chars()
        .take_while(|&character| {
            used += char_display_width(character);
            used < MOST
        })
        .collect();
    cut.push('…');
    cut
}

/// The find, go-to-line and select prompt in place of the status bar: the
/// label, the typed text with its cursor, and the border to the corner.
fn render_prompt_bar(f: &mut ratatui::Frame<'_>, area: Rect, label: &str, input: &crate::app::TextInput, style: Style) {
    let typed = input.cursor_spans(style_input(), style_input_cursor());
    let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
    let used = 2 + display_width(label) + typed_width + 1 + 1;

    let mut line = vec![Span::styled("├─", style_border()), Span::styled(label.to_string(), style)];
    line.extend(typed);
    line.extend([Span::styled(" ", style), Span::styled("─".repeat((area.width as usize).saturating_sub(used)), style_border()), Span::styled("┤", style_border())]);
    f.render_widget(Paragraph::new(Line::from(line)), area);
}

fn render_status_bar(f: &mut ratatui::Frame<'_>, area: Rect, text: String, style: Style) {
    let text_len = display_width(&text);
    let status_line = vec![
        Span::styled("├─", style_border()),
        Span::styled(text, style),
        Span::styled("─".repeat((area.width as usize).saturating_sub(text_len).saturating_sub(3)), style_border()),
        Span::styled("┤", style_border()),
    ];
    f.render_widget(Paragraph::new(Line::from(status_line)), area);
}

/// Five cells filled by how full the filesystem is. Both glyphs are Neutral
/// width, so the bar measures the same everywhere - an Ambiguous-width glyph
/// like ▓ would double under a CJK locale.
fn usage_meter(used: u64, total: u64) -> String {
    const CELLS: u64 = 5;
    let filled = used.saturating_mul(CELLS).checked_div(total).unwrap_or(0).min(CELLS);
    "▪".repeat(filled as usize) + &"▫".repeat((CELLS - filled) as usize)
}

/// The widest disk readout that leaves a dash either side: meter plus figures,
/// then figures alone, then nothing.
fn disk_readout(usage: Option<(u64, u64)>, available: usize) -> Option<String> {
    let (used, total) = usage?;
    let figures = format!("{}/{}", format_size(used), format_size(total));
    let options = [format!(" {} {} ", usage_meter(used, total), figures), format!(" {} ", figures)];
    options.into_iter().find(|text| display_width(text) + 2 <= available)
}

pub(super) fn render_bottom_panel(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState) {
    let status_style = style_title().bg(palette().selected_background);

    if let Some(Dialog::Replacing { .. }) = &app_state.dialog {
        let (find, with) = (printable_name(&app_state.recall.find_term), printable_name(&app_state.recall.replace_with));
        let question = format!(" {} ", t!("Replace \"{find}\" with \"{with}\"?   Y - Yes   N - No   A - All   Esc - Stop", find, with));
        render_status_bar(f, area, question, status_style);
        return;
    }
    // Ctrl+L's path is typed over the panel's own, at the top.
    if let Some(Dialog::Prompt(kind, input)) = &app_state.dialog
        && *kind != PromptKind::GoTo
    {
        let label = match kind {
            PromptKind::Find if app_state.recall.find_regex => t!("Find (regex, Alt+R for text):"),
            PromptKind::Replace if app_state.recall.find_regex => t!("Replace (regex, Alt+R for text):"),
            PromptKind::Find => t!("Find:"),
            PromptKind::GoToLine => t!("Go to line:"),
            PromptKind::GoToOffset => t!("Go to offset (0x for hex):"),
            PromptKind::Select => t!("Select:"),
            PromptKind::Deselect => t!("Deselect:"),
            PromptKind::Replace => t!("Replace:"),
            PromptKind::ReplaceWith => t!("With:"),
            PromptKind::Filter => t!("Filter:"),
            PromptKind::GoTo => unreachable!("typed in the path bar"),
        };
        render_prompt_bar(f, area, &format!(" {label} "), input, status_style);
        return;
    }
    if let Some(note) = &app_state.find_note {
        render_status_bar(f, area, format!(" {} ", printable_name(note)), status_style);
        return;
    }

    if let (Some(editor_state), Some(hex)) = (app_state.editor(), app_state.hex_edit()) {
        let filename = shown_name(&editor_state.file_path);
        let name_seg = if editor_state.modified { format!("{} [{}]", filename, t!("Modified")) } else { filename };
        let at_seg = t!("Offset {hex} ({decimal})", hex = format!("0x{:x}", hex.cursor), decimal = hex.cursor);
        let byte_seg = hex.bytes.get(hex.cursor).map(|byte| format!("0x{byte:02x} {byte}")).unwrap_or_default();
        let size_seg = format_size(hex.bytes.len() as u64);
        let segments = [
            name_seg.as_str(),
            at_seg.as_str(),
            byte_seg.as_str(),
            size_seg.as_str(),
            t!("F2/Ctrl+S Save"),
            t!("Tab Hex/Text"),
            t!("Ctrl+G Offset"),
            t!("Ctrl+Z/Y Undo"),
            t!("Esc Exit"),
        ];
        render_segmented_status_bar(f, area, &segments, 4);
    } else if let Some(editor_state) = app_state.editor() {
        {
            let filename = shown_name(&editor_state.file_path);
            let name_seg = if editor_state.modified { format!("{} [{}]", filename, t!("Modified")) } else { filename };
            let (line, column) = (editor_state.cursor_line + 1, editor_state.cursor_col + 1);
            let pos_seg = t!("Ln {line}, Col {column}", line, column);
            let count = editor_state.lines.len();
            let lines_seg = tn!(count, "{count} line", "{count} lines", count);
            // Who last changed the cursor's line, before the keys.
            let blame = app_state.git_blame_line().map(|blame| cut_blame(&blame));
            let mut segments = vec![name_seg.as_str(), pos_seg.as_str(), lines_seg.as_str()];
            segments.extend(blame.as_deref());
            let hints_from = segments.len();
            segments.extend([t!("F2/Ctrl+S Save"), t!("Ctrl+F Find"), t!("Ctrl+Z/Y Undo"), t!("Esc Exit")]);
            render_segmented_status_bar(f, area, &segments, hints_from);
        }
    } else if let Screen::Diff(state) = &app_state.screen {
        let at = match (state.current, state.hunks.len()) {
            (Some(current), count) => t!("Difference {at}/{count}", at = current + 1, count),
            (None, count) => tn!(count, "{count} difference", "{count} differences", count),
        };
        let rows = t!("Row {at}/{count}", at = state.scroll_offset + 1, count = state.rows.len());
        render_segmented_status_bar(f, area, &[&at, &rows, t!("F3/N Next"), t!("Shift+F3/P Previous"), t!("Esc Exit")], 2);
    } else if matches!(app_state.screen, Screen::Treemap) {
        // The chosen block: its name and share of the directory, among entries
        // with a block (non-empty, not `..`), as drawn this frame.
        let side = app_state.active_side;
        let panel = app_state.panel(side);
        let chosen = panel.state.selected().filter(|&index| app_state.treemap_sizes().iter().any(|&(entry, _)| entry == index));
        let name = chosen.and_then(|index| panel.children.get(index)).map(|item| printable_name(&item.name_full)).unwrap_or_default();
        let share = chosen
            .zip(app_state.space_map(side))
            .and_then(|(index, map)| map.percent(index).map(|percent| t!("{percent}% of {total}", percent, total = format_size(map.total))))
            .unwrap_or_default();
        render_segmented_status_bar(f, area, &[&name, &share, t!("Enter Go in"), t!("Backspace Up"), t!("Esc Exit")], 2);
    } else if let Some(viewer_state) = app_state.viewer() {
        {
            let filename = shown_name(&viewer_state.file_path);
            // Lines, not the rows of a wrapped one.
            let line_seg = t!("Line {at}/{count}", at = viewer_state.row(viewer_state.scroll_offset).0 + 1, count = viewer_state.line_count());
            let size_seg = format_size(viewer_state.file_size);
            let zoom_seg = t!("+/- Zoom {zoom}%", zoom = viewer_state.image_zoom);
            let mut segments = vec![filename.as_str()];
            // Stepped back through history: which commit, how long ago, and its
            // message.
            let commit = viewer_state.history.as_ref().and_then(|history| {
                let at = history.at?;
                let commit = history.commits.get(at)?;
                let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(commit.when.max(0) as u64);
                let ago = crate::utils::format_modified(when, crate::options::DateFormat::Relative, std::time::SystemTime::now());
                Some([t!("Commit {at}/{count}", at = history.commits.len() - at, count = history.commits.len()), ago, printable_name(&commit.subject)])
            });
            segments.extend(commit.iter().flatten().map(String::as_str));
            // Who last changed the top line, beside the position.
            let blame = app_state.git_blame_line().map(|blame| cut_blame(&blame));
            // A waveform has no lines.
            if viewer_state.mode != ViewMode::Audio {
                segments.push(line_seg.as_str());
            }
            segments.extend(blame.as_deref());
            segments.extend([size_seg.as_str(), viewer_state.syntax_name.as_str()]);
            let hints_from = segments.len();
            // The bracketed half is the current view.
            segments.push(match (viewer_state.image.is_some(), viewer_state.audio.is_some(), viewer_state.mode) {
                (true, _, ViewMode::Image) => t!("X [Image] Text Hex"),
                (true, _, ViewMode::Text) => t!("X Image [Text] Hex"),
                (true, _, ViewMode::Hex) => t!("X Image Text [Hex]"),
                (_, true, ViewMode::Audio) => t!("X [Wave] Text Hex"),
                (_, true, ViewMode::Text) => t!("X Wave [Text] Hex"),
                (_, true, ViewMode::Hex) => t!("X Wave Text [Hex]"),
                (_, _, ViewMode::Hex) => t!("X Text [Hex]"),
                _ => t!("X [Text] Hex"),
            });
            match viewer_state.mode {
                ViewMode::Image => {
                    segments.push(if viewer_state.image_fill { t!("F Fit [Fill]") } else { t!("F [Fit] Fill") });
                    segments.push(zoom_seg.as_str());
                }
                // Nothing to find in a waveform.
                ViewMode::Audio => {}
                ViewMode::Text | ViewMode::Hex => {
                    if viewer_state.mode == ViewMode::Text {
                        segments.push(if viewer_state.wrap { t!("W [Wrap]") } else { t!("W Wrap") });
                        segments.push(if viewer_state.follow.is_some() { t!("F [Follow]") } else { t!("F Follow") });
                    }
                    segments.push(t!("Ctrl+F Find"));
                }
            }
            render_segmented_status_bar(f, area, &segments, hints_from);
        }
    } else if let Some(listing) = &app_state.panel(app_state.active_side).listing {
        // A directory that has not answered yet - a silent network mount. The
        // panel shows its old contents until it does.
        let text = format!(" {} ", t!("Reading {dir}…  Esc to stop", dir = printable_name(&listing.dir.to_string_lossy())));
        render_status_bar(f, area, text, status_style);
    } else if !app_state.search_input.is_empty() {
        // Show the search string.
        let text = format!(" {} {} ", t!("Search:"), app_state.search_input);
        render_status_bar(f, area, text, status_style);
    } else {
        // Panel stats, selected/total files and size, as (count, size):
        // ("0/5", "1.2 KiB") or ("2/5", "800 B/1.2 KiB").
        let panel_stat = |children: &[crate::app::Item], selected_set: &std::collections::HashSet<std::ffi::OsString>, current_dir: &PathBuf, dir_sizes: &std::collections::HashMap<PathBuf, u64>| -> (String, String) {
            let item_size = |c: &crate::app::Item| -> u64 { if c.is_dir { dir_sizes.get(&c.path_in(current_dir)).copied().unwrap_or(0) } else { c.size_bytes } };
            let total_count = children.iter().filter(|c| !c.is_parent()).count();
            let total_size: u64 = children.iter().filter(|c| !c.is_parent()).map(&item_size).sum();

            if selected_set.is_empty() {
                (format!("0/{}", total_count), format_size(total_size))
            } else {
                let is_selected = |c: &crate::app::Item| !c.is_parent() && selected_set.contains(&c.name_os);
                let sel_count = children.iter().filter(|c| is_selected(c)).count();
                let sel_size: u64 = children.iter().filter(|c| is_selected(c)).map(item_size).sum();
                (format!("{}/{}", sel_count, total_count), format!("{}/{}", format_size(sel_size), format_size(total_size)))
            }
        };

        let (left_count, left_size) = panel_stat(&app_state.left.children, &app_state.left.selected, &app_state.left.dir, &app_state.dir_sizes);
        let (right_count, right_size) = panel_stat(&app_state.right.children, &app_state.right.selected, &app_state.right.dir, &app_state.dir_sizes);

        // " count - size " → len = 1 + count + 3 + size + 1
        let left_stat_len = 1 + left_count.len() + 3 + left_size.len() + 1;
        let right_stat_len = 1 + right_count.len() + 3 + right_size.len() + 1;

        let total_width = area.width as usize;
        let left_pad = (total_width.saturating_sub(3) / 2).saturating_sub(left_stat_len + 1);
        let right_pad = (total_width.saturating_sub(2) / 2).saturating_sub(right_stat_len + 1);

        let (left_style, right_style) = if app_state.active_side.is_left() { (style_title(), style_dir_dark()) } else { (style_dir_dark(), style_title()) };

        // Disk usage sits at the far end of each panel's dash run, shrinking to
        // a shorter form and then vanishing as the terminal narrows.
        let left_disk = disk_readout(app_state.left.disk, left_pad);
        let right_disk = disk_readout(app_state.right.disk, right_pad);
        let dashes = |pad: usize, disk: &Option<String>| pad - disk.as_ref().map_or(0, |text| display_width(text) + 1);

        let mut status_line = vec![
            Span::styled("├─", style_border()),
            Span::styled(format!(" {}", left_count), left_style),
            Span::styled(" - ", style_border()),
            Span::styled(format!("{} ", left_size), left_style),
            Span::styled("─".repeat(dashes(left_pad, &left_disk)), style_border()),
        ];
        if let Some(text) = left_disk {
            status_line.push(Span::styled(text, left_style));
            status_line.push(Span::styled("─", style_border()));
        }
        status_line.extend([
            Span::styled("┴─", style_border()),
            Span::styled(format!(" {}", right_count), right_style),
            Span::styled(" - ", style_border()),
            Span::styled(format!("{} ", right_size), right_style),
            Span::styled("─".repeat(dashes(right_pad, &right_disk)), style_border()),
        ]);
        if let Some(text) = right_disk {
            status_line.push(Span::styled(text, right_style));
            status_line.push(Span::styled("─", style_border()));
        }
        status_line.push(Span::styled("┤", style_border()));

        f.render_widget(Paragraph::new(Line::from(status_line)), area);
    }
}

/// The F-keys the current screen handles, with their actions. F8 is named for
/// F11's setting, and the viewer's F3 shows only over searchable text, not a
/// picture.
fn fkey_labels(app_state: &AppState) -> Vec<(u8, &'static str)> {
    match app_state.screen {
        Screen::Viewer(_) if app_state.can_find() => vec![(3, t!("Next")), (10, t!("Quit"))],
        Screen::Viewer(_) => vec![(10, t!("Quit"))],
        Screen::Editor(ref state) if state.hex.is_some() => vec![(2, t!("Save")), (10, t!("Quit"))],
        Screen::Editor(_) => vec![(2, t!("Save")), (3, t!("Next")), (4, t!("Replace")), (10, t!("Quit"))],
        Screen::Diff(_) => vec![(3, t!("Next")), (10, t!("Quit"))],
        Screen::Treemap => vec![(10, t!("Quit"))],
        Screen::Panels => vec![
            (1, t!("Help")),
            (2, t!("Rename")),
            (3, t!("View")),
            (4, t!("Edit")),
            (5, t!("Copy")),
            (6, t!("Move")),
            (7, t!("Mkdir")),
            (8, if app_state.options.delete_to_trash { t!("Trash") } else { t!("Delete") }),
            (9, t!("Terminal")),
            (10, t!("Quit")),
            (11, t!("Options")),
            (12, t!("Preview")),
        ],
    }
}

/// The two rows inside the bottom block, left empty by the F-key labels. They
/// show what the columns cannot: the full name, the exact byte count, the
/// timestamp's seconds, the owner, and a symlink's target - shown nowhere else.
pub(super) fn render_detail(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState) {
    let Some(detail) = &app_state.cursor_detail else {
        return;
    };
    if area.height < 2 || detail.name.is_empty() {
        return;
    }

    const NAME_MIN: usize = 16;
    let room = area.width as usize;
    let gap = "   ";

    // Every part after the first has a leading gap, so it costs its width plus
    // that.
    let cost = |parts: &[(&str, Style)]| -> usize { parts.iter().filter(|(text, _)| !text.is_empty()).map(|(text, _)| display_width(text) + gap.len()).sum() };
    let spans = |parts: &[(&str, Style)], lead: bool| -> Vec<Span<'static>> {
        let mut out: Vec<Span<'static>> = Vec::new();
        for (text, style) in parts.iter().filter(|(text, _)| !text.is_empty()) {
            let before = if out.is_empty() && !lead { "" } else { gap };
            out.push(Span::styled(format!("{before}{text}"), *style));
        }
        out
    };

    // Figures drop from the end when the row is narrow, as the F-key bar drops
    // labels, so the name survives over a timestamp. The rest of the row goes
    // to the name, shortened from the front to keep its end, where the
    // extension and whatever tells similar names apart live.
    //
    // With the space map on, the cursor entry's share of the directory - its
    // bar is the one under the cursor.
    let side = app_state.active_side;
    let share = app_state
        .space_map(side)
        .zip(app_state.panel(side).state.selected())
        .and_then(|(map, index)| map.percent(index).map(|percent| t!("{percent}% of {total}", percent, total = format_size(map.total))))
        .unwrap_or_default();
    let mut figures: Vec<(&str, Style)> = vec![(&detail.size, style_file()), (&share, style_title()), (&detail.modified, style_columns())];
    while !figures.is_empty() && NAME_MIN + cost(&figures) > room {
        figures.pop();
    }
    let mut first = vec![Span::styled(tail_of(&detail.name, room.saturating_sub(cost(&figures))), style_title())];
    first.extend(spans(&figures, true));

    let owner: Vec<(&str, Style)> = vec![(&detail.owner, style_columns()), (&detail.attributes, style_file())];
    let mut second = spans(&owner, false);
    // In an impostor hunt, what the file really is, before all else.
    if let Some(verdict) = detail.path.as_deref().and_then(|path| app_state.impostor_verdict(path)) {
        let verdict = format!("{gap}{}", verdict.describe());
        let left = room.saturating_sub(cost(&owner));
        if left >= 8 {
            second.push(Span::styled(head_of(&verdict, left), Style::default().fg(crate::display::drive_led_colors().1)));
        }
    } else if let Some(link) = &detail.link {
        let arrow = format!("{gap}\u{2192} ");
        let left = room.saturating_sub(cost(&owner) + display_width(&arrow));
        if left >= 4 {
            second.push(Span::styled(format!("{arrow}{}", tail_of(link, left)), style_dir()));
        }
    } else if let Some(origin) = detail.origin.as_ref().filter(|_| app_state.options.download_origin) {
        // Cut from the end, unlike a name: the site is at the front, and it is
        // what is asked.
        let from = format!("{gap}{} ", t!("from"));
        let left = room.saturating_sub(cost(&owner) + display_width(&from));
        if left >= 8 {
            second.push(Span::styled(format!("{from}{}", head_of(origin, left)), style_dir()));
        }
    }

    for (offset, row_spans) in [(0, first), (1, second)] {
        let row = Rect::new(area.x, area.y + offset, area.width, 1);
        f.render_widget(Paragraph::new(Line::from(row_spans)), row);
    }
}

/// The last `room` columns of a name, marking the cut. Shortening from the
/// front keeps the end, where the extension is and similar names usually
/// differ.
pub(super) fn tail_of(text: &str, room: usize) -> String {
    let text = &printable_name(text);
    if display_width(text) <= room {
        return text.to_string();
    }
    if room <= 3 {
        return ".".repeat(room);
    }

    let mut kept: Vec<char> = Vec::new();
    let mut used = 3; // the dots standing in for what was cut
    for character in text.chars().rev() {
        let width = display_width(&character.to_string()).max(1);
        if used + width > room {
            break;
        }
        used += width;
        kept.push(character);
    }
    kept.reverse();
    format!("...{}", kept.into_iter().collect::<String>())
}

/// The first `room` columns of a text, marking the cut - for an address,
/// whose site is at the front.
pub(super) fn head_of(text: &str, room: usize) -> String {
    let text = &printable_name(text);
    if display_width(text) <= room {
        return text.to_string();
    }
    if room <= 3 {
        return ".".repeat(room);
    }

    let mut kept = String::new();
    let mut used = 3; // the dots standing in for what was cut
    for character in text.chars() {
        let width = display_width(&character.to_string()).max(1);
        if used + width > room {
            break;
        }
        used += width;
        kept.push(character);
    }
    format!("{kept}...")
}

/// The F-key hints along the bottom border, centred with dashes between, as
/// block titles would be - but drawn individually, so a click knows which it
/// hit. Those that do not fit whole drop from the end: a half label reads worse
/// than none.
pub(super) fn render_fkey_bar(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState, drawn: &mut Drawn) {
    f.render_widget(Block::default().borders(Borders::LEFT | Borders::BOTTOM | Borders::RIGHT).border_type(crate::display::border_type()).border_style(style_border()), area);

    // Two corners, then labels with dashes between. The last label's trailing
    // space can fall off unnoticed, hence the spare column.
    let mut labels = Vec::new();
    let mut used = 2;
    for (key, name) in fkey_labels(app_state) {
        let label = format!(" F{key} {name} ");
        let needed = used + display_width(&label) + usize::from(!labels.is_empty());
        if needed > area.width as usize + 1 {
            break;
        }
        used = needed;
        labels.push((key, label));
    }

    drawn.fkey_hits.clear();
    let room = area.width.saturating_sub(2);
    let total = (used - 2) as u16;
    let mut x = area.x + 1 + room.saturating_sub(total) / 2;
    let y = area.bottom().saturating_sub(1);
    for (key, label) in labels {
        let width = (display_width(&label) as u16).min(area.right().saturating_sub(x));
        let cell = Rect::new(x, y, width, 1);
        // " F5 Copy ": the F-key drawn as keys are, its name as is.
        let (fkey, name) = label.trim_start().split_once(' ').unwrap_or((label.trim_start(), ""));
        let spans = vec![Span::styled(" ", style_title()), Span::styled(fkey.to_string(), style_key()), Span::styled(format!(" {name}"), style_title())];
        f.render_widget(Paragraph::new(Line::from(spans)), cell);
        drawn.fkey_hits.push((cell, key));
        x += width + 1;
    }
}
