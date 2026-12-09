//! The popups over the panels, and their sizing and layout: one width for all,
//! no taller than the panels.

use super::*;

/// The area inside a popup's border where its body is laid out.
pub(super) fn popup_inner(area: Rect) -> Rect {
    area.inner(Margin { vertical: 1, horizontal: 2 })
}

/// Lay a popup's lines out inside its border, centred, with blank rows between
/// them while everything fits.
///
/// A widget per line with a deeper margin each time costs two rows per line,
/// and once the popup is shorter than that the innermost widget gets a
/// zero-height area and silently draws nothing. The first line lost is the
/// last, the one naming the keys that answer - so the dialog would ask a
/// question with no visible answer. Here the blank rows go before any content
/// does.
///
/// A line wider than the popup wraps instead of being clipped - an error naming
/// a long path, or a dozen file names being copied, at spaces; a row of keys,
/// between keys. If that needs more rows than there is room for, the longest
/// line is shortened, so the key line still shows.
///
/// Returns each line's starting row, or None for one past the bottom.
fn popup_body(f: &mut ratatui::Frame<'_>, area: Rect, lines: Vec<Line<'static>>) -> Vec<Option<u16>> {
    let inner = popup_inner(area);
    let room = inner.height as usize;

    let blocks = fit_rows(lines.into_iter().map(|line| wrap_line(line, inner.width as usize)).collect(), room);
    let rows: usize = blocks.iter().map(Vec::len).sum();
    let airy = (rows + blocks.len()).saturating_sub(1);
    let mut body: Vec<Line> = Vec::with_capacity(airy.max(rows));
    let mut starts = Vec::with_capacity(blocks.len());
    for (index, block) in blocks.into_iter().enumerate() {
        if index > 0 && airy <= room {
            body.push(Line::from(""));
        }
        starts.push(body.len());
        body.extend(block);
    }

    // Centre the block in the remaining space.
    let padding = room.saturating_sub(body.len()) / 2;
    let mut out = vec![Line::from(""); padding];
    out.extend(body);
    f.render_widget(Paragraph::new(out).alignment(Alignment::Center), inner);
    starts.into_iter().map(|start| (padding + start < room).then(|| inner.y + (padding + start) as u16)).collect()
}

/// The rows a popup line takes at `width`. A single-style line wraps at spaces;
/// a key row from key_hints, between keys. Anything else built from several
/// spans - a text field with its cursor - already keeps to its width.
pub(super) fn wrap_line(line: Line<'static>, width: usize) -> Vec<Line<'static>> {
    if width == 0 || line.width() <= width {
        return vec![line];
    }
    if line.spans.len() != 1 {
        return wrap_at_gaps(line, width);
    }
    let style = line.spans[0].style;
    wrap_text(&line.spans[0].content, width)
        .into_iter()
        .map(|row| Line {
            spans: vec![Span::styled(row, style)],
            style: line.style,
            alignment: line.alignment,
        })
        .collect()
}

/// A key row broken into rows of at most `width` columns, between one
/// key-and-action pair and the next - at the gaps key_hints leaves (two or more
/// unstyled spaces), which go at a break. A pair too wide alone gets its own
/// row. A line without such gaps is left as is.
fn wrap_at_gaps(line: Line<'static>, width: usize) -> Vec<Line<'static>> {
    let is_gap = |span: &Span<'_>| span.style == Style::default() && span.content.len() >= 2 && span.content.chars().all(|c| c == ' ');
    if !line.spans.iter().any(is_gap) {
        return vec![line];
    }
    let row = |spans: Vec<Span<'static>>| Line {
        spans,
        style: line.style,
        alignment: line.alignment,
    };
    let mut rows = Vec::new();
    let (mut current, mut used): (Vec<Span<'static>>, usize) = (Vec::new(), 0);
    let mut gap: Option<Span<'static>> = None;
    let mut part: Vec<Span<'static>> = Vec::new();
    let flush = |part: &mut Vec<Span<'static>>, gap: &mut Option<Span<'static>>, current: &mut Vec<Span<'static>>, used: &mut usize, rows: &mut Vec<Line<'static>>| {
        if part.is_empty() {
            return;
        }
        let part_width: usize = part.iter().map(Span::width).sum();
        let gap_width = gap.as_ref().map_or(0, Span::width);
        if !current.is_empty() && *used + gap_width + part_width > width {
            rows.push(row(std::mem::take(current)));
            *used = 0;
        } else if !current.is_empty()
            && let Some(gap) = gap.take()
        {
            *used += gap.width();
            current.push(gap);
        }
        *gap = None;
        *used += part_width;
        current.append(part);
    };
    for span in line.spans.iter().cloned() {
        if is_gap(&span) {
            flush(&mut part, &mut gap, &mut current, &mut used, &mut rows);
            gap = Some(span);
        } else {
            part.push(span);
        }
    }
    flush(&mut part, &mut gap, &mut current, &mut used, &mut rows);
    if !current.is_empty() {
        rows.push(row(current));
    }
    rows
}

/// Key rows, each broken to `width` as needed, and centred: what a list popup
/// shows under its list.
pub(super) fn hint_rows(hints: &[&str], width: usize) -> Vec<Line<'static>> {
    hints.iter().flat_map(|hint| wrap_line(key_hints(hint).centered(), width)).collect()
}

/// Text broken into rows of at most `width` columns, at spaces, and inside a
/// word only when it is wider than a row.
pub(super) fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut used = 0;
    for word in text.split(' ') {
        if used > 0 && used + 1 + display_width(word) > width {
            rows.push(std::mem::take(&mut row));
            used = 0;
        }
        if used > 0 {
            row.push(' ');
            used += 1;
        }
        for character in word.chars() {
            let cell = UnicodeWidthChar::width(character).unwrap_or(0);
            if used > 0 && used + cell > width {
                rows.push(std::mem::take(&mut row));
                used = 0;
            }
            row.push(character);
            used += cell;
        }
    }
    if !row.is_empty() || rows.is_empty() {
        rows.push(row);
    }
    rows
}

/// Shorten the longest of a popup's lines until all fit in `room` rows, marking
/// the cut. The others - the question, the answering keys - are a row or two
/// each, and must be seen.
pub(super) fn fit_rows(mut blocks: Vec<Vec<Line<'static>>>, room: usize) -> Vec<Vec<Line<'static>>> {
    let rows: usize = blocks.iter().map(Vec::len).sum();
    if rows <= room {
        return blocks;
    }
    let Some(longest) = (0..blocks.len()).max_by_key(|&index| blocks[index].len()) else {
        return blocks;
    };
    let others = rows - blocks[longest].len();
    let keep = room.saturating_sub(others).max(1);
    let block = &mut blocks[longest];
    if keep < block.len() {
        block.truncate(keep);
        if let Some(span) = block.last_mut().and_then(|line| line.spans.last_mut()) {
            let mut text = span.content.to_string();
            // Room for the mark: the row was full, or nearly.
            text.pop();
            text.push('…');
            span.content = text.into();
        }
    }
    blocks
}

pub(super) fn render_error_popup(f: &mut ratatui::Frame<'_>, area: Rect, message: &str) {
    let popup_area = popup_rect(20, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Error")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    popup_body(f, popup_area, vec![Line::from(Span::styled(printable_name(message), style_title()))]);
}

/// R on Alt+G: the revisions to open, grouped by kind, narrowed by typing. Each
/// with its name, age and message.
pub(super) fn render_revision_popup(f: &mut ratatui::Frame<'_>, area: Rect, list: &crate::app::RevisionList) {
    use crate::git::RevisionKind;
    let popup_area = popup_rect(60, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Open a revision as a folder")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // The field, hint and a blank row above the list; a blank row and the keys
    // below.
    let hints = hint_rows(&[t!("Type to narrow    Up/Down - Choose    Enter - Open    Esc - Close")], width);
    let rows = (inner.height as usize).saturating_sub(4 + hints.len());

    let label = format!("{} ", t!("Filter:"));
    let label_width = display_width(&label);
    let typed = list.input.cursor_spans_within(width.saturating_sub(label_width), style_input(), style_input_cursor());
    let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
    let mut field = vec![Span::styled(label, style_columns())];
    field.extend(typed);
    field.push(Span::styled(" ".repeat(width.saturating_sub(label_width + typed_width)), style_input()));
    let mut lines = vec![Line::from(field), Line::from(Span::styled(t!("A branch, a tag, HEAD~3, stash@{0}"), style_file())), Line::from("")];

    let kind_name = |kind: RevisionKind| match kind {
        RevisionKind::Branch => t!("Branches"),
        RevisionKind::Remote => t!("Remote"),
        RevisionKind::Tag => t!("Tags"),
        RevisionKind::Stash => t!("Stashes"),
        RevisionKind::Commit => t!("Commits"),
    };
    let kinds = [RevisionKind::Branch, RevisionKind::Remote, RevisionKind::Tag, RevisionKind::Stash, RevisionKind::Commit];
    let kind_width = kinds.iter().map(|&kind| display_width(kind_name(kind))).max().unwrap_or(0) + 2;
    let name_width = list.shown.iter().map(|&at| display_width(&list.all[at].name) + 2).max().unwrap_or(0).min(28);
    let now = std::time::SystemTime::now();
    let ages: Vec<String> = list
        .shown
        .iter()
        .map(|&at| {
            list.all[at]
                .when
                .and_then(|when| u64::try_from(when).ok())
                .map(|when| format_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(when), crate::options::DateFormat::Relative, now))
                .unwrap_or_default()
        })
        .collect();
    let age_width = ages.iter().map(|age| display_width(age)).max().unwrap_or(0) + 2;

    if list.shown.is_empty() {
        lines.push(Line::from(Span::styled(t!("Enter opens \"{typed}\" as written", typed = printable_name(list.input.text.trim())), style_file())));
    }
    let first = if rows > 0 && list.index >= rows { list.index + 1 - rows } else { 0 };
    for (number, &at) in list.shown.iter().enumerate().skip(first).take(rows) {
        let revision = &list.all[at];
        // A kind's name on its first visible row.
        let opens_kind = number == first || list.all[list.shown[number - 1]].kind != revision.kind;
        let kind = if opens_kind { kind_name(revision.kind) } else { "" };
        let mark = if revision.current { "• " } else { "  " };
        let name = cut_to(&printable_name(&revision.name), name_width.saturating_sub(4));
        let mut text = format!(
            "{kind:<kind_width$}{mark}{name:<width$}{age:>age_width$}  {subject}",
            width = name_width.saturating_sub(2),
            age = ages[number],
            subject = printable_name(&revision.subject)
        );
        text = cut_to(&text, width);
        let pad = " ".repeat(width.saturating_sub(display_width(&text)));
        let style = if number == list.index { style_title().bg(palette().selected_background) } else { style_dir() };
        lines.push(Line::from(Span::styled(format!("{text}{pad}"), style)));
    }
    while lines.len() < rows + 4 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn render_create_popup(f: &mut ratatui::Frame<'_>, area: Rect, is_dir: bool, input: &TextInput) {
    let popup_area = popup_rect(20, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", if is_dir { t!("Create Directory") } else { t!("Create File") }), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    // Padded to full width so the highlight reads as an input field. Paragraph
    // styles spans, not the row, so a bare line would colour only the typed
    // characters.
    let typed = input.cursor_spans(style_input(), style_input_cursor());
    let width = popup_inner(popup_area).width as usize;
    let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
    let left = width.saturating_sub(typed_width) / 2;
    let mut spans = vec![Span::raw(" ".repeat(left))];
    spans.extend(typed);
    spans.push(Span::raw(" ".repeat(width.saturating_sub(left + typed_width))));
    let input_line = Line::from(spans).style(style_input());
    popup_body(f, popup_area, vec![input_line, key_hints(t!("Enter - Create    Esc - Cancel"))]);
}

pub(super) fn render_delete_popup(f: &mut ratatui::Frame<'_>, area: Rect, items: &[(PathBuf, bool)], to_trash: bool) {
    let count = items.len();
    let popup_area = popup_rect(30, area);

    // Which kind of delete it is, stated plainly: one can be undone and the
    // other cannot.
    let title = match (to_trash, count, count == 1 && items[0].1) {
        (true, 1, true) => t!("Move to trash: directory").to_string(),
        (true, 1, false) => t!("Move to trash: file").to_string(),
        (false, 1, true) => t!("Delete: directory").to_string(),
        (false, 1, false) => t!("Delete: file").to_string(),
        (true, count, _) => tn!(count, "Move to trash: {count} item", "Move to trash: {count} items", count),
        (false, count, _) => tn!(count, "Delete: {count} item", "Delete: {count} items", count),
    };
    let title = format!(" {title} ");

    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let mut lines = Vec::new();
    if count == 1 {
        let name = shown_name(&items[0].0);
        let question = if to_trash { t!("Move \"{name}\" to the trash?", name) } else { t!("Delete \"{name}\" permanently?", name) };
        lines.push(Line::from(Span::styled(question, style_title())));
    } else {
        let names: Vec<String> = items.iter().map(|(path, _)| shown_name(path)).collect();
        let question = if to_trash {
            tn!(count, "Move {count} item to the trash?", "Move {count} items to the trash?", count)
        } else {
            tn!(count, "Delete {count} item permanently?", "Delete {count} items permanently?", count)
        };
        lines.push(Line::from(Span::styled(question, style_title())));
        lines.push(Line::from(Span::styled(names.join(", "), style_file())));
    }
    if !to_trash {
        lines.push(Line::from(Span::styled(t!("This cannot be undone"), style_file())));
    }
    lines.push(key_hints(t!("Y / Enter - Yes    N / Esc - No")));
    popup_body(f, popup_area, lines);
}

/// Alt+G: the selection, and git's actions for it - or, after D, whether to
/// discard its changes.
pub(super) fn render_git_popup(f: &mut ratatui::Frame<'_>, area: Rect, items: &[(PathBuf, bool)], discarding: bool) {
    let popup_area = popup_rect(30, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(" Git ", style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let names: Vec<String> = items.iter().map(|(path, _)| shown_name(path)).collect();
    let mut lines = vec![Line::from(Span::styled(names.join(", "), style_file()))];
    if discarding {
        lines.push(Line::from(Span::styled(t!("Discard the changes that are not staged?"), style_title())));
        lines.push(Line::from(Span::styled(t!("This cannot be undone"), style_file())));
        lines.push(key_hints(t!("Y / Enter - Yes    N / Esc - No")));
    } else {
        lines.push(key_hints(t!("S - Stage    U - Unstage    D - Discard changes")));
        lines.push(key_hints(t!("C - Compare with HEAD    Esc - Close")));
        lines.push(key_hints(t!("R - Open a revision as a folder")));
    }
    popup_body(f, popup_area, lines);
}

/// A clash during a copy or move: both files' sizes and dates, to weigh which
/// to keep, and the answers.
fn render_job_clash(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState, clash: &crate::app::JobClash) {
    let popup_area = popup_rect(40, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Already there")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let folder = clash.dest.parent().map(|parent| printable_name(&parent.to_string_lossy())).unwrap_or_default();
    // Size and date, and which is newer - what Overwrite older uses.
    //
    // Rounded as the panels round them, unless that makes two different sizes
    // look equal - then exact to the byte, since telling them apart is the
    // point.
    let exact = clash.source_size != clash.dest_size && clash.source_size.map(format_size) == clash.dest_size.map(format_size);
    let width = if exact { 15 } else { 9 };
    // Labels padded to the wider one, and "newer" to its width in the current
    // language, so the columns align either way.
    let (new_label, existing_label, newer_label) = (t!("New"), t!("Existing"), t!("newer"));
    let label_width = display_width(new_label).max(display_width(existing_label));
    let describe = |label: &str, size: Option<u64>, modified: Option<std::time::SystemTime>, other: Option<std::time::SystemTime>| {
        let label = format!("{label}{}", " ".repeat(label_width.saturating_sub(display_width(label))));
        let size = size.map(|bytes| if exact { format!("{} B", grouped(bytes)) } else { format_size(bytes) }).unwrap_or_else(|| "?".to_string());
        let date = modified.map(|at| format_exact(at, app_state.options.date_format)).unwrap_or_else(|| "?".to_string());
        let newer = matches!((modified, other), (Some(this), Some(that)) if this > that);
        let newer = if newer { format!("  {newer_label}") } else { " ".repeat(display_width(newer_label) + 2) };
        format!("{label}  {size:>width$}  {date}{newer}")
    };
    let mut lines = vec![Line::from(Span::styled(t!("\"{name}\" is already in {folder}", name = shown_name(&clash.dest), folder), style_title()))];
    // Copied under another name, the new one is not the name in the question.
    if clash.source.file_name() != clash.dest.file_name() {
        lines.push(Line::from(Span::styled(t!("to be replaced by \"{name}\"", name = shown_name(&clash.source)), style_file())));
    }
    lines.extend([
        Line::from(Span::styled(describe(new_label, clash.source_size, clash.source_modified, clash.dest_modified), style_file())),
        Line::from(Span::styled(describe(existing_label, clash.dest_size, clash.dest_modified, clash.source_modified), style_file())),
        key_hints(t!("Y - Overwrite    N - Skip    K - Keep both")),
        key_hints(t!("A - Overwrite all    S - Skip all    B - Keep both all")),
        key_hints(t!("O - Overwrite all older    Esc - Abort")),
    ]);
    if app_state.quit_armed {
        lines.push(key_hints(t!("F10 again - Quit")));
    }
    popup_body(f, popup_area, lines);
}

/// A bar of `width` cells filled by `fraction`. The disk meter's two glyphs,
/// both Neutral width - an Ambiguous-width glyph would double under a CJK
/// locale and push the bar out of the popup.
fn progress_bar(fraction: f64, width: usize) -> String {
    let filled = ((fraction.clamp(0.0, 1.0) * width as f64).round() as usize).min(width);
    "\u{25aa}".repeat(filled) + &"\u{25ab}".repeat(width - filled)
}

/// A copy, move or delete's progress. Held back a moment after the job starts,
/// so the many that finish at once never flash a popup.
pub(super) fn render_transfer_popup(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState) {
    let Some(job) = &app_state.workers.job else {
        return;
    };
    if let Some(clash) = &job.clash {
        render_job_clash(f, area, app_state, clash);
        return;
    }
    if let Some(problem) = &job.problem {
        render_job_problem(f, area, job.kind, problem, app_state.quit_armed);
        return;
    }
    if let Some(short) = &job.room {
        render_job_room(f, area, short, app_state.quit_armed);
        return;
    }
    if let Some(too_big) = &job.too_big {
        render_job_too_big(f, area, too_big, app_state.quit_armed);
        return;
    }
    let elapsed = job.started.elapsed();
    if elapsed < TRANSFER_POPUP_DELAY {
        return;
    }

    let title = if job.is_cancelling() {
        t!("Cancelling")
    } else {
        match job.kind {
            TransferKind::Copy => t!("Copying"),
            TransferKind::Join => t!("Joining"),
            TransferKind::Restore => t!("Putting back"),
            TransferKind::Move => t!("Moving"),
            TransferKind::Delete => t!("Deleting"),
            TransferKind::Trash => t!("Moving to trash"),
            TransferKind::Extract => t!("Extracting"),
            TransferKind::Pack => t!("Packing"),
            TransferKind::Update => t!("Updating the archive"),
            TransferKind::Checksum => t!("Checksumming"),
            TransferKind::Sync => t!("Synchronizing"),
            TransferKind::Undo => t!("Undoing"),
            TransferKind::DirEdit => t!("Applying the edits"),
            TransferKind::Duplicates => t!("Looking for duplicates"),
            TransferKind::Ghosts => t!("Hunting ghosts"),
            TransferKind::Impostors => t!("Unmasking impostors"),
            TransferKind::Tree => t!("Reading the tree"),
            TransferKind::Dossier => t!("Summing up"),
            TransferKind::Send => t!("Sending"),
            TransferKind::Lock => t!("Locking"),
            TransferKind::Unlock => t!("Unlocking"),
        }
    };
    let title = format!(" {title} ");
    let outrun = app_state.options.outrun_bar;
    let popup_area = popup_rect(if outrun { 60 } else { 30 }, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let name = shown_name(&job.current);
    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    // The scene's rows: all but the name, the share done, the detail and a
    // blank row around each.
    let scene_rows = (inner.height as usize).saturating_sub(7);

    // The counting pass runs before any bytes move, so at first there is
    // nothing to measure against, and a rename has nothing to count.
    let bar_width = popup_area.width.saturating_sub(14) as usize;
    let bar = match job.fraction() {
        Some(fraction) => format!("{} {:>3.0}%", progress_bar(fraction, bar_width), fraction * 100.0),
        None => t!("Counting...").to_string(),
    };

    // After one F10 the offer stays up for the rest of the job, so the screen
    // always shows how to escape a job that will not finish.
    let hint = if app_state.quit_armed { t!("Esc - Cancel    F10 again - Quit") } else { t!("Esc - Cancel") };

    // A copy moves bytes and a delete removes entries, so each is counted in
    // its own unit instead of forcing both into one figure.
    let detail = match (job.kind, job.total) {
        (TransferKind::Delete, Some(total)) if total > 0 => {
            format!("{}    {hint}", tn!(total, "{done} of {total} entry", "{done} of {total} entries", done = job.done, total))
        }
        (TransferKind::Trash, Some(total)) if total > 0 => {
            format!("{}    {hint}", tn!(total, "{done} of {total} item", "{done} of {total} items", done = job.done, total))
        }
        (_, Some(total)) if total > 0 => {
            let rate = job.done as f64 / elapsed.as_secs_f64().max(0.001);
            format!("{}    {hint}", t!("{done} of {total} at {rate}/s", done = format_size(job.done), total = format_size(total), rate = format_size(rate as u64)))
        }
        _ => hint.to_string(),
    };

    // One paragraph, not a widget per line: stacked margins cost two rows each,
    // silently leaving nothing to draw in once the popup is short.
    let mut lines = vec![Line::from(""), Line::from(Span::styled(name.to_string(), style_title())), Line::from("")];
    if outrun && scene_rows >= SCENE_ROWS {
        let frame = (elapsed.as_millis() / 100) as u64;
        lines.extend(outrun_scene(inner.width as usize, scene_rows, job.fraction().unwrap_or(0.0), frame, job.is_cancelling()));
        lines.push(Line::from(""));
        let share = match job.fraction() {
            Some(fraction) => format!("{:>3.0}%", fraction * 100.0),
            None => t!("Counting...").to_string(),
        };
        lines.push(Line::from(Span::styled(share, style_columns())));
    } else {
        lines.push(Line::from(Span::styled(bar, style_columns())));
    }
    lines.push(Line::from(""));
    lines.push(key_hints(&detail));
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), inner);
}

/// An entry a copy, move or delete could not handle. Shown at once, whatever
/// the progress popup's delay: the job is stopped until answered.
fn render_job_problem(f: &mut ratatui::Frame<'_>, area: Rect, kind: TransferKind, problem: &crate::app::JobProblem, quit_armed: bool) {
    let title = match kind {
        TransferKind::Copy => t!("Cannot copy"),
        TransferKind::Join => t!("Cannot join"),
        TransferKind::Restore => t!("Cannot put back"),
        TransferKind::Move => t!("Cannot move"),
        TransferKind::Delete => t!("Cannot delete"),
        TransferKind::Trash => t!("Cannot move to trash"),
        TransferKind::Extract => t!("Cannot extract"),
        TransferKind::Pack => t!("Cannot pack"),
        TransferKind::Update => t!("Cannot update the archive"),
        TransferKind::Checksum | TransferKind::Duplicates | TransferKind::Dossier | TransferKind::Ghosts | TransferKind::Impostors | TransferKind::Tree => t!("Cannot read"),
        TransferKind::Sync => t!("Cannot synchronize"),
        TransferKind::Undo => t!("Cannot undo"),
        TransferKind::DirEdit => t!("Cannot apply the edits"),
        TransferKind::Send => t!("Cannot send"),
        TransferKind::Lock => t!("Cannot lock"),
        TransferKind::Unlock => t!("Cannot unlock"),
    };
    let title = format!(" {title} ");
    let popup_area = popup_rect(30, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let hint = t!("R - Retry    S - Skip    A - Skip all    Esc - Abort");
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(shown_name(&problem.path), style_title())),
        Line::from(""),
        Line::from(Span::styled(printable_name(&problem.message), style_columns())),
        Line::from(""),
        key_hints(hint),
    ];
    // What the trash refuses can still be deliberately deleted for good.
    if kind == TransferKind::Trash {
        lines.push(key_hints(t!("D - Delete permanently")));
    }
    if quit_armed {
        lines.push(key_hints(t!("F10 again - Quit")));
    }
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center).wrap(ratatui::widgets::Wrap { trim: true }), popup_area.inner(Margin { vertical: 1, horizontal: 2 }));
}

/// Not enough room on a filesystem for what a copy or move is about to write,
/// asked before writing. Shown at once: the job waits on it.
fn render_job_room(f: &mut ratatui::Frame<'_>, area: Rect, short: &crate::fs_ops::Shortfall, quit_armed: bool) {
    let title = format!(" {} ", t!("Not enough room"));
    let popup_area = popup_rect(30, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(printable_name(&crate::app::room_needed(short)), style_columns())),
        Line::from(""),
        key_hints(t!("R - Check again    C - Go on anyway    Esc - Cancel")),
    ];
    if quit_armed {
        lines.push(key_hints(t!("F10 again - Quit")));
    }
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center).wrap(ratatui::widgets::Wrap { trim: true }), popup_area.inner(Margin { vertical: 1, horizontal: 2 }));
}

/// A file too large for its destination's file size limit, asked before
/// writing: split it into fitting pieces, or skip it.
fn render_job_too_big(f: &mut ratatui::Frame<'_>, area: Rect, too_big: &crate::app::TooBig, quit_armed: bool) {
    let title = format!(" {} ", t!("Too big for one file"));
    // Taller than the room question: its path often wraps.
    let popup_area = popup_rect(45, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let said = t!("{size}, and {path} takes files of up to {limit}", size = format_size(too_big.size), path = too_big.dir.display(), limit = format_size(too_big.limit));
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(shown_name(&too_big.path), style_title())),
        Line::from(""),
        Line::from(Span::styled(printable_name(&said), style_columns())),
        Line::from(""),
        key_hints(t!("P - Split into pieces    S - Skip    Esc - Cancel")),
    ];
    if quit_armed {
        lines.push(key_hints(t!("F10 again - Quit")));
    }
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center).wrap(ratatui::widgets::Wrap { trim: true }), popup_area.inner(Margin { vertical: 1, horizontal: 2 }));
}

/// Asks before a save overwrites what another program wrote since the editor
/// read the file: the file as it was and as it is now, and the answers. A
/// deleted file is reported as such, and cannot be reloaded.
pub(super) fn render_disk_changed_popup(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState, opened: Option<crate::app::DiskStamp>, now: Option<crate::app::DiskStamp>) {
    let popup_area = popup_rect(40, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Changed on disk")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let name = app_state.editor().map(|state| shown_name(&state.file_path)).unwrap_or_default();
    let (when_opened, now_label) = (t!("When opened"), t!("Now"));
    let label_width = display_width(when_opened).max(display_width(now_label)) + 1;
    let stamp = |label: &str, stamp: Option<crate::app::DiskStamp>| {
        let shown = match stamp {
            Some(stamp) => {
                let date = stamp.modified.map(|at| format_exact(at, app_state.options.date_format)).unwrap_or_else(|| "?".to_string());
                format!("{:>9}  {date}", format_size(stamp.size))
            }
            None => t!("not there").to_string(),
        };
        let pad = " ".repeat(label_width.saturating_sub(display_width(label)));
        Line::from(Span::styled(format!("{label}{pad}{shown}"), style_file()))
    };
    let mut lines = match now {
        Some(_) => vec![Line::from(Span::styled(t!("\"{name}\" has changed since it was opened", name), style_title()))],
        None => vec![Line::from(Span::styled(t!("\"{name}\" is no longer there", name), style_title()))],
    };
    lines.push(stamp(when_opened, opened));
    lines.push(stamp(now_label, now));
    let keys = match now {
        Some(_) => t!("O - Overwrite it    R - Reload, losing your edits"),
        None => t!("O - Save it again"),
    };
    lines.push(key_hints(keys));
    lines.push(key_hints(t!("Esc - Back to editing")));
    popup_body(f, popup_area, lines);
}

/// Alt+F7: the search's start, the fields, and their contents.
pub(super) fn render_find_files_form(f: &mut ratatui::Frame<'_>, area: Rect, start: &Path, form: &crate::app::FindForm) {
    let popup_area = popup_rect(45, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Find files")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let width = popup_inner(popup_area).width as usize;
    let labels = crate::app::find_fields();
    let (in_label, regex_label) = (t!("In"), t!("Regex"));
    // As wide as the widest label in any language, plus a gap.
    let label_width = labels.iter().chain([&in_label, &regex_label]).map(|label| display_width(label)).max().unwrap_or(0) + 2;
    let label = |label: &str| format!("{label}{}", " ".repeat(label_width.saturating_sub(display_width(label))));
    // The focused field has the cursor and a bar behind it; the others show
    // their content.
    let field = |name: &str, input: &TextInput, focused: bool| {
        let room = width.saturating_sub(label_width);
        let mut spans = vec![Span::styled(label(name), style_columns())];
        let typed = if focused {
            input.cursor_spans_within(room, style_input(), style_input_cursor())
        } else {
            vec![Span::styled(tail_of(&input.text, room), style_file())]
        };
        let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
        spans.extend(typed);
        // The bar belongs to the field; the label beside it keeps its colour on
        // its intended background.
        let padding = " ".repeat(room.saturating_sub(typed_width));
        spans.push(if focused { Span::styled(padding, style_input()) } else { Span::raw(padding) });
        Line::from(spans)
    };
    popup_body(
        f,
        popup_area,
        vec![
            // Padded like the fields, so labels align.
            Line::from(Span::styled(
                format!("{}{:<room$}", label(in_label), tail_of(&start.to_string_lossy(), width.saturating_sub(label_width)), room = width.saturating_sub(label_width)),
                style_file(),
            )),
            field(labels[0], &form.fields[0], form.focus == 0),
            field(labels[1], &form.fields[1], form.focus == 1),
            field(labels[2], &form.fields[2], form.focus == 2),
            field(labels[3], &form.fields[3], form.focus == 3),
            {
                let focused = form.focus == crate::app::FIND_REGEX_ROW;
                let check = format!("[{}] {}", if form.regex { "x" } else { " " }, t!("Containing is a regular expression"));
                let room = width.saturating_sub(label_width);
                let check = format!("{:<room$}", tail_of(&check, room));
                Line::from(vec![Span::styled(label(regex_label), style_columns()), Span::styled(check, if focused { style_input() } else { style_file() })])
            },
            Line::from(Span::styled(t!("Name as + takes it: *.jpg;*.png, or */ for directories. Lower case matches either case"), style_columns())),
            Line::from(Span::styled(t!("Size as >10M, <1K or 1M..10M; Modified as <7d, >1y, 1d..7d, 2026-10-01 or >2026-10-01"), style_columns())),
            key_hints(t!("Tab - Field  Space - Regex  Enter - Find  Esc - Cancel")),
        ],
    );
}

/// The Find files results: the search's progress and its results, relative to
/// its start, with the cursor on one. Returns how many results fit, for PageUp
/// and PageDown.
pub(super) fn render_find_files_results(f: &mut ratatui::Frame<'_>, area: Rect, search: &crate::app::Search) -> usize {
    let popup_area = popup_rect(80, area);
    let title = format!(" {} {} ", t!("Find:"), printable_name(&search.label));
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // A status row, a blank below it, and one for the keys.
    let hint = if search.done {
        t!("Enter - Go to    F - Feed to panel    Esc - Close")
    } else {
        t!("Enter - Go to    F - Feed to panel    Esc - Stop and close")
    };
    let hints = hint_rows(&[hint], width);
    let rows = (inner.height as usize).saturating_sub(2 + hints.len());

    let found = search.results.len();
    let status = match &search.looking_in {
        Some(dir) => {
            let said = format!("{} ", tn!(found, "{found} found, searching", "{found} found, searching", found));
            format!("{said}{}", tail_of(&dir.to_string_lossy(), width.saturating_sub(display_width(&said) + 1)))
        }
        None if found == 0 => t!("Nothing found").to_string(),
        None => tn!(found, "{found} found", "{found} found", found),
    };
    let status = match search.unreadable {
        0 => status,
        count => format!("{status} - {}", tn!(count, "{count} directory could not be read", "{count} directories could not be read", count)),
    };

    let mut lines = vec![Line::from(Span::styled(status, style_title())), Line::from("")];
    // The scroll stays where the cursor last pushed it, unless the list has
    // since grown and can show more - and the cursor always stays visible,
    // however the terminal resized.
    let mut first = search.scroll.min(found.saturating_sub(rows)).min(search.cursor);
    if rows > 0 && search.cursor >= first + rows {
        first = search.cursor + 1 - rows;
    }
    for (index, (path, is_dir)) in search.results.iter().enumerate().skip(first).take(rows) {
        let shown = path.strip_prefix(&search.start).unwrap_or(path).to_string_lossy().into_owned();
        let shown = if *is_dir { format!("{shown}{}", std::path::MAIN_SEPARATOR) } else { shown };
        // Shortened from the front, keeping the name.
        let text = tail_of(&shown, width);
        let pad = " ".repeat(width.saturating_sub(display_width(&text)));
        let style = match (index == search.cursor, *is_dir) {
            (true, _) => style_title().bg(palette().selected_background),
            (false, true) => style_dir(),
            (false, false) => style_file(),
        };
        lines.push(Line::from(Span::styled(format!("{text}{pad}"), style)));
    }
    while lines.len() < rows + 2 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
    rows
}

/// Alt+A: a field per attribute, the focused one barred as in Find files. With
/// one entry, the resulting mode is shown beside its field.
pub(super) fn render_attributes_popup(f: &mut ratatui::Frame<'_>, area: Rect, form: &AttributesForm) -> Vec<(Rect, u16)> {
    let popup_area = popup_rect(50, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Attributes")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let width = popup_inner(popup_area).width as usize;
    const LABEL: usize = 10;
    // Room kept after the mode for its result.
    const BECOMES: usize = 12;
    let what = match form.items.as_slice() {
        [(path, false)] => t!("File \"{name}\"", name = shown_name(path)),
        [(path, true)] => t!("Directory \"{name}\"", name = shown_name(path)),
        items => tn!(
            items.len(),
            "{count} item - a field left as it is, or empty, changes nothing",
            "{count} items - a field left as it is, or empty, changes nothing",
            count = items.len()
        ),
    };
    let mut lines = vec![Line::from(Span::styled(tail_of(&what, width), style_file()))];
    for (index, field) in form.fields.iter().enumerate() {
        let focused = index == form.focus;
        let becomes = match (field.kind, form.items.as_slice(), form.modes.first()) {
            (AttributeKind::Mode, [(_, is_dir)], Some(&mode)) => crate::attributes::ModeChange::parse(&field.input.text).ok().map(|change| mode_preview(change.apply(mode, *is_dir))),
            _ => None,
        };
        let room = width.saturating_sub(LABEL + if field.kind == AttributeKind::Mode { BECOMES } else { 0 });
        let mut spans = vec![Span::styled(format!("{:<LABEL$}", field.kind.label()), style_columns())];
        let typed = if focused {
            field.input.cursor_spans_within(room, style_input(), style_input_cursor())
        } else {
            vec![Span::styled(tail_of(&field.input.text, room), style_file())]
        };
        let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
        spans.extend(typed);
        let padding = " ".repeat(room.saturating_sub(typed_width));
        spans.push(if focused { Span::styled(padding, style_input()) } else { Span::raw(padding) });
        // Lines are centred, so the mode's row is kept as wide as the rest.
        if field.kind == AttributeKind::Mode {
            spans.push(Span::styled(format!("{:>BECOMES$}", becomes.unwrap_or_default()), style_file()));
        }
        lines.push(Line::from(spans));
    }
    if form.fields.len() > 1 {
        lines.push(Line::from(Span::styled(t!("Mode as 755 or u+x,go-w; owner and group by name or number"), style_columns())));
    }
    lines.push(key_hints(t!("Tab - Next field    Enter - Apply    Esc - Cancel")));
    // Each field's row, for clicks: lines span the body, so the text starts
    // right after the label.
    let inner = popup_inner(popup_area);
    let starts = popup_body(f, popup_area, lines);
    starts[1..=form.fields.len()].iter().flatten().map(|&y| (Rect::new(inner.x, y, inner.width, 1), inner.x + LABEL as u16)).collect()
}

#[cfg(unix)]
fn mode_preview(mode: u32) -> String {
    crate::fs_ops::mode_string(mode)
}

#[cfg(not(unix))]
fn mode_preview(_mode: u32) -> String {
    String::new()
}

/// Ctrl+D: the bookmarks, numbered for 1 to 9, the active panel's directory
/// marked if listed. Each is shortened from the front, keeping the end that
/// tells them apart.
pub(super) fn render_bookmarks_popup(f: &mut ratatui::Frame<'_>, area: Rect, list: &[PathBuf], index: usize, here: &Path) {
    let popup_area = popup_rect(60, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Bookmarks")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // A blank row and two key rows below the list.
    let hints = hint_rows(&[t!("Enter/1-9 - Go    A/Ins - Add here    D/Del - Remove"), t!("Shift+Up/Down - Move    Esc - Close")], width);
    let rows = (inner.height as usize).saturating_sub(1 + hints.len());

    let mut lines = Vec::new();
    if list.is_empty() {
        lines.push(Line::from(Span::styled(t!("No bookmarks yet - A keeps the panel's directory"), style_file())));
    }
    let first = if rows > 0 && index >= rows { index + 1 - rows } else { 0 };
    for (number, path) in list.iter().enumerate().skip(first).take(rows) {
        let shown = from_home(path);
        let label = if number < 9 { format!("{} ", number + 1) } else { "  ".to_string() };
        let mark = if path == here { "• " } else { "  " };
        let room = width.saturating_sub(label.len() + mark.len());
        let text = format!("{label}{mark}{}", tail_of(&printable_name(&shown), room));
        let pad = " ".repeat(width.saturating_sub(display_width(&text)));
        let style = if number == index { style_title().bg(palette().selected_background) } else { style_dir() };
        lines.push(Line::from(Span::styled(format!("{text}{pad}"), style)));
    }
    while lines.len() < rows + 1 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
}

/// Alt+Shift+B: the mixtapes, numbered for 1 to 9, each with its size, the
/// playing one marked. A name being typed appears in place of the tape's name -
/// or, for a new one, on its own row after the highlight.
pub(super) fn render_mixtapes_popup(f: &mut ratatui::Frame<'_>, area: Rect, tapes: &crate::options::Mixtapes, list: &crate::app::MixtapeList) {
    let popup_area = popup_rect(60, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Mixtapes")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // A blank row and two key rows below the list. While naming, the name's
    // keys, with a row reserved as the list's keys would need, so the list does
    // not jump.
    let mut hints = if list.naming.is_some() {
        hint_rows(&[t!("Enter - OK    Esc - Cancel")], width)
    } else {
        hint_rows(&[t!("Enter/1-9 - Show    Space - Play    N/Ins - New"), t!("R/F2 - Rename    D/Del - Remove    Esc - Close")], width)
    };
    if list.naming.is_some() {
        hints.push(Line::from(""));
    }
    let rows = (inner.height as usize).saturating_sub(1 + hints.len());

    // The rows as listed, including a new tape being named.
    let new_at = list.naming.as_ref().filter(|naming| !naming.renaming).map(|_| if tapes.tapes.is_empty() { 0 } else { list.index + 1 });
    let mut entries: Vec<Option<usize>> = (0..tapes.tapes.len()).map(Some).collect();
    if let Some(at) = new_at {
        entries.insert(at, None);
    }
    let highlight = new_at.unwrap_or(list.index);

    let mut lines = Vec::new();
    if entries.is_empty() {
        lines.push(Line::from(Span::styled(t!("No mixtapes yet - N starts one"), style_file())));
    }
    let first = if rows > 0 && highlight >= rows { highlight + 1 - rows } else { 0 };
    for (row, entry) in entries.iter().enumerate().skip(first).take(rows) {
        let selected = row == highlight;
        let base = if selected { style_title().bg(palette().selected_background) } else { style_dir() };
        let tape = entry.and_then(|index| tapes.tapes.get(index));
        let label = match entry {
            Some(index) if *index < 9 => format!("{} ", index + 1),
            _ => "  ".to_string(),
        };
        let mark = if entry.is_some() && *entry == Some(tapes.playing) { "▶ " } else { "  " };
        let count = tape.map(|tape| tn!(tape.items.len(), "{count} entry", "{count} entries", count = tape.items.len())).unwrap_or_default();
        let room = width.saturating_sub(label.len() + 2 + display_width(&count) + 1);
        let mut spans = vec![Span::styled(format!("{label}{mark}"), base)];
        match &list.naming {
            Some(naming) if selected => spans.extend(naming.input.cursor_spans_within(room, style_input(), style_input_cursor())),
            _ => spans.push(Span::styled(tail_of(&printable_name(tape.map_or("", |tape| tape.name.as_str())), room), base)),
        }
        let used: usize = spans.iter().map(|span| display_width(&span.content)).sum();
        spans.push(Span::styled(format!("{count:>0$}", width.saturating_sub(used)), base));
        lines.push(Line::from(spans));
    }
    while lines.len() < rows + 1 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
}

/// Alt+M: the user's commands, each with what it runs, numbered and laid out
/// like the bookmarks.
pub(super) fn render_user_menu_popup(f: &mut ratatui::Frame<'_>, area: Rect, menu: &crate::app::UserMenu) {
    let popup_area = popup_rect(60, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("User Menu")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // A blank row and one key row below the list.
    let hints = hint_rows(&[t!("Enter/1-9 - Run    E - Edit the menu    Esc - Close")], width);
    let rows = (inner.height as usize).saturating_sub(1 + hints.len());

    let mut lines = Vec::new();
    if menu.entries.is_empty() {
        lines.push(Line::from(Span::styled(t!("No commands yet - E adds them, as label = command, in"), style_file())));
        if let Some(file) = &menu.file {
            lines.push(Line::from(Span::styled(tail_of(&from_home(file), width), style_dir())));
        }
    }
    // Labels in a column as wide as the longest, commands after.
    let label_width = menu.entries.iter().map(|entry| display_width(&printable_name(&entry.label))).max().unwrap_or(0).min(width / 2);
    let first = if rows > 0 && menu.index >= rows { menu.index + 1 - rows } else { 0 };
    for (number, entry) in menu.entries.iter().enumerate().skip(first).take(rows) {
        let key = if number < 9 { format!("{} ", number + 1) } else { "  ".to_string() };
        let label = cut_to(&printable_name(&entry.label), label_width);
        let label = format!("{label}{}", " ".repeat(label_width.saturating_sub(display_width(&label))));
        let room = width.saturating_sub(key.len() + label_width + 3);
        let command = cut_to(&printable_name(&entry.command), room);
        let used = key.len() + label_width + 3 + display_width(&command);
        let pad = " ".repeat(width.saturating_sub(used));
        let (style, quiet) = if number == menu.index {
            (style_title().bg(palette().selected_background), style_columns().bg(palette().selected_background))
        } else {
            (style_dir(), style_columns())
        };
        lines.push(Line::from(vec![Span::styled(format!("{key}{label}   "), style), Span::styled(format!("{command}{pad}"), quiet)]));
    }
    while lines.len() < rows + 1 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
}

/// Alt+O: the programs that can open the file, named in a column with what each
/// runs - laid out like the user menu.
pub(super) fn render_open_with_popup(f: &mut ratatui::Frame<'_>, area: Rect, menu: &crate::app::OpenWith) {
    let popup_area = popup_rect(60, area);
    let name = menu.path.file_name().map(|name| printable_name(&name.to_string_lossy())).unwrap_or_default();
    let title = format!(" {} ", t!("Open {name} With", name = cut_to(&name, (popup_area.width as usize).saturating_sub(16))));
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    let hints = hint_rows(&[t!("Enter/1-9 - Open    E - Edit associations    Esc - Close")], width);
    let rows = (inner.height as usize).saturating_sub(1 + hints.len());

    let mut lines = Vec::new();
    let label_width = menu.openers.iter().map(|opener| display_width(&printable_name(&opener.label))).max().unwrap_or(0).min(width / 2);
    let first = if rows > 0 && menu.index >= rows { menu.index + 1 - rows } else { 0 };
    for (number, opener) in menu.openers.iter().enumerate().skip(first).take(rows) {
        let key = if number < 9 { format!("{} ", number + 1) } else { "  ".to_string() };
        let label = cut_to(&printable_name(&opener.label), label_width);
        let label = format!("{label}{}", " ".repeat(label_width.saturating_sub(display_width(&label))));
        let room = width.saturating_sub(key.len() + label_width + 3);
        let detail = if opener.terminal { format!("[{}] {}", t!("terminal"), opener.detail) } else { opener.detail.clone() };
        let detail = cut_to(&printable_name(&detail), room);
        let used = key.len() + label_width + 3 + display_width(&detail);
        let pad = " ".repeat(width.saturating_sub(used));
        let (style, quiet) = if number == menu.index {
            (style_title().bg(palette().selected_background), style_columns().bg(palette().selected_background))
        } else {
            (style_dir(), style_columns())
        };
        lines.push(Line::from(vec![Span::styled(format!("{key}{label}   "), style), Span::styled(format!("{detail}{pad}"), quiet)]));
    }
    while lines.len() < rows + 1 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
}

/// F2 with a selection: the pattern, find and replace and case, and below them
/// every old name beside its new one, with what blocks any that cannot be done.
/// Returns how many table rows fit, for paging, and the scroll clamped to them.
pub(super) fn render_multi_rename_popup(f: &mut ratatui::Frame<'_>, area: Rect, rename: &crate::app::MultiRename) -> (usize, usize) {
    let popup_area = popup_rect(80, area);
    let count = rename.entries.len();
    let title = format!(" {} ", tn!(count, "Rename {count} Entry", "Rename {count} Entries", count));
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    let labels = [t!("Name"), t!("Find"), t!("Replace"), t!("Case")];
    let label_width = labels.iter().map(|label| display_width(label)).max().unwrap_or(0) + 2;
    let label = |label: &str| format!("{label}{}", " ".repeat(label_width.saturating_sub(display_width(label))));
    let room = width.saturating_sub(label_width);

    let mut lines = Vec::new();
    for (index, name) in labels[..3].iter().enumerate() {
        let input = &rename.fields[index];
        let mut spans = vec![Span::styled(label(name), style_columns())];
        let focused = rename.focus == index;
        let typed = if focused {
            input.cursor_spans_within(room, style_input(), style_input_cursor())
        } else {
            vec![Span::styled(tail_of(&input.text, room), style_file())]
        };
        let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
        spans.extend(typed);
        let padding = " ".repeat(room.saturating_sub(typed_width));
        spans.push(if focused { Span::styled(padding, style_input()) } else { Span::raw(padding) });
        lines.push(Line::from(spans));
    }
    let case = format!("◂ {} ▸", rename.case.label());
    let case_style = if rename.focus == crate::app::CASE_ROW { style_input() } else { style_file() };
    lines.push(Line::from(vec![Span::styled(label(labels[3]), style_columns()), Span::styled(case, case_style)]));
    for hint in [
        t!("[N] name   [E] extension   [C] counter"),
        t!("[N2-5] letters 2 to 5   [C10+5:3] from 10, by 5, 3 digits"),
        t!("[Exif:date] [Tag:artist] [Pdf:title] - from inside the file"),
    ] {
        lines.push(Line::from(Span::styled(cut_to(hint, width), style_columns())));
    }
    lines.push(Line::from(""));

    // Old names on the left, new on the right, each half the width.
    let half = width.saturating_sub(3) / 2;
    let pad = |text: &str, to: usize| format!("{text}{}", " ".repeat(to.saturating_sub(display_width(text))));
    lines.push(Line::from(vec![Span::styled(pad(t!("Old name"), half), style_title()), Span::styled(format!("   {}", t!("New name")), style_title())]));
    // Above the table, and the blank row and keys below it.
    let rows = (inner.height as usize).saturating_sub(lines.len() + 2);
    let room = rows.max(1);
    let scroll = rename.scroll.min(rename.entries.len().saturating_sub(room));
    let preview = rename.preview();
    for (entry, (new, problem)) in rename.entries.iter().zip(&preview).skip(scroll).take(rows) {
        let old = cut_to(&printable_name(&entry.old), half);
        let mut spans = vec![Span::styled(pad(&old, half), style_dir()), Span::styled(" → ", style_columns())];
        match problem {
            Some(problem) => {
                let note = format!("  {}", problem.label());
                let new = cut_to(&printable_name(new), half.saturating_sub(display_width(&note)));
                spans.push(Span::styled(new, Style::new().fg(palette().selected_marker)));
                spans.push(Span::styled(note, Style::new().fg(palette().selected_marker).add_modifier(Modifier::BOLD)));
            }
            None if *new == entry.old => spans.push(Span::styled(cut_to(&printable_name(new), half), style_columns())),
            None => spans.push(Span::styled(cut_to(&printable_name(new), half), style_file())),
        }
        lines.push(Line::from(spans));
    }
    let problems = preview.iter().filter(|(_, problem)| problem.is_some()).count();
    while lines.len() < (inner.height as usize).saturating_sub(1) {
        lines.push(Line::from(""));
    }
    let keys = if problems > 0 {
        let said = tn!(problems, "{problems} cannot be renamed as it stands    Esc - Cancel", "{problems} cannot be renamed as they stand    Esc - Cancel", problems);
        Line::from(Span::styled(cut_to(&said, width), Style::new().fg(palette().selected_marker))).centered()
    } else {
        key_hints(&cut_to(t!("Tab - Field   ←/→ - Case   Enter - Rename   Esc - Cancel"), width)).centered()
    };
    lines.push(keys);
    f.render_widget(Paragraph::new(lines), inner);
    (room, scroll)
}

/// Alt+S: the plan. Each differing entry by relative path, each side's size and
/// age, and between them the action: copied either way, deleted from the side
/// that has it, or left. The newer of two files is brighter. Returns how many
/// rows fit, and the scroll clamped to them and the cursor.
pub(super) fn render_sync_popup(f: &mut ratatui::Frame<'_>, area: Rect, plan: &crate::app::SyncPlan, date_format: crate::options::DateFormat) -> (usize, usize) {
    use crate::app::SyncAction;
    // As wide as the panels: a path plus both sides' sizes and ages.
    let panels = screen_layout(area)[2];
    let popup_area = centered(panels, (panels.width as usize).saturating_sub(4).max(1), popup_rect(80, area).height as usize);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Synchronize")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    let half = width.saturating_sub(5) / 2;
    let mut lines = vec![Line::from(vec![
        Span::styled(format!("{:<half$}", tail_of(&plan.left.to_string_lossy(), half)), style_dir()),
        Span::styled("     ", style_columns()),
        Span::styled(tail_of(&plan.right.to_string_lossy(), half), style_dir()),
    ])];
    let found = plan.entries.len();
    let mut status = match &plan.looking_in {
        Some(dir) => {
            let said = format!("{} ", tn!(found, "{found} differs, comparing", "{found} differ, comparing", found));
            let dir = if dir.as_os_str().is_empty() { ".".to_string() } else { dir.to_string_lossy().into_owned() };
            format!("{said}{}", tail_of(&dir, width.saturating_sub(display_width(&said))))
        }
        None if found == 0 => t!("The directories hold the same files").to_string(),
        None => tn!(found, "{found} differs", "{found} differ", found),
    };
    match plan.unreadable {
        0 => {}
        count => status.push_str(&format!(" - {}", tn!(count, "{count} directory could not be read", "{count} directories could not be read", count))),
    }
    lines.push(Line::from(Span::styled(status, style_title())));
    lines.push(Line::from(""));

    // Each side: its size and age, in the panels' date format.
    let now = std::time::SystemTime::now();
    // Ages drop when the path would be left too little room.
    let dated = width >= 2 * (9 + 1 + 16) + 7 + 16;
    let side_width = if dated { 9 + 1 + 16 } else { 9 };
    let path_width = width.saturating_sub(2 * side_width + 7);
    let side = |side: Option<crate::sync::Entry>| match side {
        None => format!("{:side_width$}", ""),
        Some(side) => {
            let size = if side.is_dir { "<DIR>".to_string() } else { crate::utils::format_size(side.size) };
            if !dated {
                return format!("{:>9}", cut_to(&size, 9));
            }
            let date = side.modified.map(|time| crate::utils::format_modified(time, date_format, now)).unwrap_or_default();
            format!("{:>9} {:<16}", cut_to(&size, 9), cut_to(&date, 16))
        }
    };
    // Three columns, whatever the language calls a delete.
    let del = format!("{:<3}", cut_to(t!("del"), 3));
    let (delete_left, delete_right) = (format!(" ✗ {del} "), format!(" {del} ✗ "));
    let rows = (inner.height as usize).saturating_sub(lines.len() + 3);
    let room = rows.max(1);
    let mut scroll = plan.scroll.min(plan.entries.len().saturating_sub(room)).min(plan.cursor);
    if rows > 0 && plan.cursor >= scroll + rows {
        scroll = plan.cursor + 1 - rows;
    }
    for (index, entry) in plan.entries.iter().enumerate().skip(scroll).take(rows) {
        let difference = &entry.difference;
        let mut path = difference.path.to_string_lossy().into_owned();
        if entry.is_dir() {
            path.push(std::path::MAIN_SEPARATOR);
        }
        let path = tail_of(&printable_name(&path), path_width);
        let (arrow, arrow_style) = match entry.action {
            SyncAction::ToRight => ("  ──▶  ", style_dir()),
            SyncAction::ToLeft => ("  ◀──  ", style_dir()),
            SyncAction::DeleteLeft => (delete_left.as_str(), Style::new().fg(palette().selected_marker).add_modifier(Modifier::BOLD)),
            SyncAction::DeleteRight => (delete_right.as_str(), Style::new().fg(palette().selected_marker).add_modifier(Modifier::BOLD)),
            SyncAction::Skip if difference.left.is_some() && difference.right.is_some() => ("   ≠   ", style_columns()),
            SyncAction::Skip => ("       ", style_columns()),
        };
        let newer = difference.newer();
        let side_style = |is_newer: bool| if is_newer { style_file() } else { style_columns() };
        let mut spans = vec![
            Span::styled(format!("{path:<path_width$}"), style_dir()),
            Span::styled(side(difference.left), side_style(newer != Some(Side::Right))),
            Span::styled(arrow, arrow_style),
            Span::styled(side(difference.right), side_style(newer != Some(Side::Left))),
        ];
        if index == plan.cursor {
            for span in &mut spans {
                span.style = span.style.bg(palette().selected_background);
            }
        }
        lines.push(Line::from(spans));
    }
    while lines.len() < (inner.height as usize).saturating_sub(2) {
        lines.push(Line::from(""));
    }
    let [right, left, deleting, skipped] = plan.counts();
    let tally = format!(
        "{right} ──▶    {left} ◀──    {}    {}",
        t!("{deleting} to delete", deleting),
        tn!(skipped, "{skipped} left as it is", "{skipped} left as they are", skipped)
    );
    lines.push(Line::from(Span::styled(cut_to(&tally, width), style_title())).centered());
    let keys = if plan.armed {
        Line::from(Span::styled(
            cut_to(&t!("Enter again to run, deleting {deleting}    Any other key - Not yet", deleting), width),
            Style::new().fg(palette().selected_marker).add_modifier(Modifier::BOLD),
        ))
        .centered()
    } else if !plan.done {
        key_hints(&cut_to(t!("Comparing...    Esc - Stop and close"), width)).centered()
    } else {
        key_hints(&cut_to(t!("→ ← Copy  Del Delete  Space Leave  > < Mirror  R Reset  Enter Run  Esc Close"), width)).centered()
    };
    lines.push(keys);
    f.render_widget(Paragraph::new(lines), inner);
    (room, scroll)
}

/// `text` at most `room` columns, cut from the end with an ellipsis.
pub(super) fn cut_to(text: &str, room: usize) -> String {
    if display_width(text) <= room {
        return text.to_string();
    }
    let mut used = 0;
    let mut kept: String = text
        .chars()
        .take_while(|&character| {
            used += char_display_width(character);
            used < room
        })
        .collect();
    if room > 0 {
        kept.push('…');
    }
    kept
}

/// A directory with home as ~, as Ctrl+L parses it.
fn from_home(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| !home.as_os_str().is_empty());
    match home.as_ref().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.to_string_lossy()),
        None => path.to_string_lossy().into_owned(),
    }
}

/// Alt+Down: visited directories, newest first, under the narrowing words, the
/// active panel's own marked - laid out like the bookmarks.
pub(super) fn render_history_popup(f: &mut ratatui::Frame<'_>, area: Rect, list: &crate::app::HistoryList, here: &Path) {
    let popup_area = popup_rect(60, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", if list.jump { t!("Jump to a directory") } else { t!("Directory History") }), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // The field and a blank row above the list; a blank row and the keys below.
    let hints = hint_rows(&[t!("Type to narrow    Up/Down - Choose    Enter - Go    Esc - Close")], width);
    let rows = (inner.height as usize).saturating_sub(3 + hints.len());

    let label = format!("{} ", t!("Filter:"));
    let label_width = display_width(&label);
    let typed = list.input.cursor_spans_within(width.saturating_sub(label_width), style_input(), style_input_cursor());
    let mut field = vec![Span::styled(label, style_columns())];
    let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
    field.extend(typed);
    field.push(Span::styled(" ".repeat(width.saturating_sub(label_width + typed_width)), style_input()));
    let mut lines = vec![Line::from(field), Line::from("")];

    if list.shown.is_empty() {
        lines.push(Line::from(Span::styled(t!("Nothing visited matches"), style_file())));
    }
    let first = if rows > 0 && list.index >= rows { list.index + 1 - rows } else { 0 };
    for (number, path) in list.shown.iter().enumerate().skip(first).take(rows) {
        let mark = if path == here { "• " } else { "  " };
        let text = format!("{mark}{}", tail_of(&printable_name(&from_home(path)), width.saturating_sub(mark.len())));
        let pad = " ".repeat(width.saturating_sub(display_width(&text)));
        let style = if number == list.index { style_title().bg(palette().selected_background) } else { style_dir() };
        lines.push(Line::from(Span::styled(format!("{text}{pad}"), style)));
    }
    while lines.len() < rows + 3 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
}

/// Ctrl+P: the field, and below it every matching command as F1 words it - its
/// keys in F1's colour - the chosen one lit.
pub(super) fn render_palette_popup(f: &mut ratatui::Frame<'_>, area: Rect, view: &crate::app::PaletteView) {
    let popup_area = popup_rect(60, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Command palette")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // The field and a blank row above the list; a blank row and the keys below.
    let hints = hint_rows(&[t!("Type to narrow    Up/Down - Choose    Enter - Run    Esc - Close")], width);
    let rows = (inner.height as usize).saturating_sub(3 + hints.len());

    let label = format!("{} ", t!("Filter:"));
    let label_width = display_width(&label);
    let typed = view.input.cursor_spans_within(width.saturating_sub(label_width), style_input(), style_input_cursor());
    let mut field = vec![Span::styled(label, style_columns())];
    let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
    field.extend(typed);
    field.push(Span::styled(" ".repeat(width.saturating_sub(label_width + typed_width)), style_input()));
    let mut lines = vec![Line::from(field), Line::from("")];

    if view.shown.is_empty() {
        lines.push(Line::from(Span::styled(t!("No command matches"), style_file())));
    }
    let first = if rows > 0 && view.index >= rows { view.index + 1 - rows } else { 0 };
    for (number, command) in view.shown().enumerate().skip(first).take(rows) {
        let chosen = number == view.index;
        let lit = |style: Style| if chosen { style.bg(palette().selected_background) } else { style };
        // Indented as F1 indents a key line, so keys are picked out the same
        // way.
        let text = format!("   {}", tail_of(command.text, width.saturating_sub(2)));
        let mut spans: Vec<Span> = Vec::new();
        for (run, is_key) in super::help::key_runs(&text) {
            let run = if spans.is_empty() && run.trim().is_empty() { " ".to_string() } else { run };
            spans.push(Span::styled(run, lit(if is_key { style_key() } else { style_file() })));
        }
        let used: usize = spans.iter().map(|span| display_width(&span.content)).sum();
        spans.push(Span::styled(" ".repeat(width.saturating_sub(used)), lit(style_file())));
        lines.push(Line::from(spans));
    }
    while lines.len() < rows + 3 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
}

/// A panel's repository branches, the checked-out one marked, to switch.
/// Returns each drawn row and its branch, for clicks.
pub(super) fn render_branches_popup(f: &mut ratatui::Frame<'_>, area: Rect, list: &BranchList) -> Vec<(Rect, usize)> {
    // As tall as the list, up to the bookmarks' height: the border, a margin
    // row above and below, and the blank row and keys below.
    let most = popup_rect(60, area);
    let popup_area = centered(most, most.width as usize, list.names.len() + 6);
    let title = format!(" {} {} ", t!("Branches:"), shown_name(&list.dir));
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    let width = inner.width as usize;
    // A blank row and one key row below the list.
    let hints = hint_rows(&[t!("Enter/Click - Switch    Esc - Close")], width);
    let rows = (inner.height as usize).saturating_sub(1 + hints.len());
    let first = if rows > 0 && list.index >= rows { list.index + 1 - rows } else { 0 };

    let mut lines = Vec::new();
    let mut hits = Vec::new();
    for (number, name) in list.names.iter().enumerate().skip(first).take(rows) {
        let mark = if Some(number) == list.current { "• " } else { "  " };
        let text = format!("{mark}{}", tail_of(&printable_name(name), width.saturating_sub(mark.len())));
        let pad = " ".repeat(width.saturating_sub(display_width(&text)));
        let style = if number == list.index { style_title().bg(palette().selected_background) } else { style_dir() };
        hits.push((Rect::new(inner.x, inner.y + lines.len() as u16, inner.width, 1), number));
        lines.push(Line::from(Span::styled(format!("{text}{pad}"), style)));
    }
    while lines.len() < rows + 1 {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    f.render_widget(Paragraph::new(lines), inner);
    hits
}

/// How a destination is asked for, each sentence written whole: one built from
/// a verb and a preposition only reads right in English.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Destination {
    Copy,
    /// The first of a file's pieces, joining them all back into it.
    Join,
    Move,
    Symlink,
    HardLink,
    Extract,
    Pack,
}

impl Destination {
    fn title(self, count: usize, is_dir: bool) -> String {
        use Destination::*;
        match (self, count, is_dir) {
            (Extract, _, _) => t!("Extract archive").to_string(),
            (Join, _, _) => t!("Join pieces").to_string(),
            (Copy, 1, false) => t!("Copy file").to_string(),
            (Copy, 1, true) => t!("Copy directory").to_string(),
            (Copy, count, _) => tn!(count, "Copy {count} item", "Copy {count} items", count),
            (Move, 1, false) => t!("Move file").to_string(),
            (Move, 1, true) => t!("Move directory").to_string(),
            (Move, count, _) => tn!(count, "Move {count} item", "Move {count} items", count),
            (Symlink, 1, false) => t!("Symlink file").to_string(),
            (Symlink, 1, true) => t!("Symlink directory").to_string(),
            (Symlink, count, _) => tn!(count, "Symlink {count} item", "Symlink {count} items", count),
            (HardLink, 1, false) => t!("Hard link file").to_string(),
            (HardLink, 1, true) => t!("Hard link directory").to_string(),
            (HardLink, count, _) => tn!(count, "Hard link {count} item", "Hard link {count} items", count),
            (Pack, 1, false) => t!("Pack file").to_string(),
            (Pack, 1, true) => t!("Pack directory").to_string(),
            (Pack, count, _) => tn!(count, "Pack {count} item", "Pack {count} items", count),
        }
    }

    /// What goes, and where: one by name, several by count.
    fn source(self, count: usize, name: &str, names: &str) -> String {
        use Destination::*;
        match (self, count) {
            (Copy, 1) => t!("Copy \"{name}\" to:", name),
            (Copy, count) => tn!(count, "Copy {count} item to: {names}", "Copy {count} items to: {names}", count, names),
            (Move, 1) => t!("Move \"{name}\" to:", name),
            (Move, count) => tn!(count, "Move {count} item to: {names}", "Move {count} items to: {names}", count, names),
            (Symlink, 1) => t!("Symlink \"{name}\" at:", name),
            (Symlink, count) => tn!(count, "Symlink {count} item at: {names}", "Symlink {count} items at: {names}", count, names),
            (HardLink, 1) => t!("Hard link \"{name}\" at:", name),
            (HardLink, count) => tn!(count, "Hard link {count} item at: {names}", "Hard link {count} items at: {names}", count, names),
            (Extract, _) => t!("Extract \"{name}\" to:", name),
            (Join, _) => t!("Join \"{name}\" and the pieces after it into:", name),
            (Pack, 1) => t!("Pack \"{name}\" into:", name),
            (Pack, count) => tn!(count, "Pack {count} item into: {names}", "Pack {count} items into: {names}", count, names),
        }
    }

    fn enter(self) -> &'static str {
        match self {
            Destination::Copy => t!("Enter - Copy"),
            Destination::Join => t!("Enter - Join"),
            Destination::Move => t!("Enter - Move"),
            Destination::Symlink => t!("Enter - Symlink"),
            Destination::HardLink => t!("Enter - Hard link"),
            Destination::Extract => t!("Enter - Extract"),
            Destination::Pack => t!("Enter - Pack"),
        }
    }
}

/// F5, F6 and Ctrl+Shift+F5: the selection, and a field for its destination.
/// `also` is a key the dialog answers besides Enter and Esc.
pub(super) fn render_destination_popup(f: &mut ratatui::Frame<'_>, area: Rect, sources: &[(PathBuf, bool)], kind: Destination, input: &TextInput, also: Option<&str>) {
    let popup_area = popup_rect(35, area);
    let count = sources.len();

    let title = format!(" {} ", kind.title(count, sources.first().is_some_and(|(_, is_dir)| *is_dir)));

    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let name = sources.first().map(|(source, _)| shown_name(source)).unwrap_or_default();
    let names: Vec<String> = sources.iter().map(|(source, _)| shown_name(source)).collect();
    let source_msg = kind.source(count, &name, &names.join(", "));

    // The destination, popup-wide, scrolling to keep the cursor visible on a
    // longer path. Padded to full width so the highlight reads as an input
    // field.
    let width = popup_inner(popup_area).width as usize;
    let typed = input.cursor_spans_within(width, style_input(), style_input_cursor());
    let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
    let mut spans = typed;
    spans.push(Span::raw(" ".repeat(width.saturating_sub(typed_width))));
    let input_line = Line::from(spans).style(style_input());

    popup_body(
        f,
        popup_area,
        vec![
            Line::from(Span::styled(source_msg, style_title())),
            input_line,
            key_hints(&[Some(kind.enter()), also, Some(t!("Esc - Cancel"))].into_iter().flatten().collect::<Vec<_>>().join("    ")),
        ],
    );
}

/// Alt+P: what is packed and the archive's name, asked like a copy's
/// destination, and below it the compression level, one-for-each, and whether
/// the sources are then deleted.
pub(super) fn render_pack_popup(f: &mut ratatui::Frame<'_>, area: Rect, form: &crate::app::PackForm) {
    use crate::app::{PACK_AGAIN_ROW, PACK_LEAVE_OUT_ROW, PACK_LEVEL_ROW, PACK_MOVE_ROW, PACK_NAME_ROW, PACK_PASSWORD_ROW, PACK_SEPARATE_ROW};
    use crate::fs_ops::{PackFormat, PackLevel};
    let popup_area = popup_rect(50, area);
    let sources = &form.sources;
    let count = sources.len();
    let kind = Destination::Pack;
    let title = format!(" {} ", kind.title(count, sources.first().is_some_and(|(_, is_dir)| *is_dir)));
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let name = sources.first().map(|(source, _)| shown_name(source)).unwrap_or_default();
    let names: Vec<String> = sources.iter().map(|(source, _)| shown_name(source)).collect();
    let source_msg = kind.source(count, &name, &names.join(", "));

    let width = popup_inner(popup_area).width as usize;
    let input_line = if form.focus == PACK_NAME_ROW {
        let typed = form.input.cursor_spans_within(width, style_input(), style_input_cursor());
        let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
        let mut spans = typed;
        spans.push(Span::raw(" ".repeat(width.saturating_sub(typed_width))));
        Line::from(spans).style(style_input())
    } else {
        Line::from(Span::styled(format!("{:<width$}", tail_of(&form.input.text, width)), style_file()))
    };

    // An option, its row drawn like a field when focused.
    let row = |text: String, focus: usize, dim: bool| {
        let text = format!("{:<width$}", tail_of(&text, width));
        let style = if form.focus == focus {
            style_input()
        } else if dim {
            style_columns()
        } else {
            style_file()
        };
        Line::from(Span::styled(text, style))
    };
    let check = |on: bool| if on { "[x]" } else { "[ ]" };
    let level = match form.level {
        PackLevel::Fast => tc!("compression", "Fast"),
        PackLevel::Normal => tc!("compression", "Normal"),
        PackLevel::Best => tc!("compression", "Best"),
    };
    // A plain tar has no level: shown faded, as it would be. Nor does a tar
    // take a password.
    let format = PackFormat::of(std::path::Path::new(&form.input.text));
    let compresses = format.is_none_or(PackFormat::has_levels);
    let lockable = format.is_none_or(|format| matches!(format, PackFormat::Zip | PackFormat::SevenZ));

    // A field under its label, labels equally wide; a password shown as dots.
    let labels = [t!("Leave out"), t!("Password"), t!("Again")];
    let label_width = labels.iter().map(|label| display_width(label)).max().unwrap_or(0) + 2;
    let room = width.saturating_sub(label_width);
    let field = |label: &str, input: &TextInput, focus: usize, secret: bool, dim: bool| {
        let shown = if secret { input.masked() } else { input.clone() };
        let mut spans = vec![Span::styled(format!("{label}:{}", " ".repeat(label_width.saturating_sub(display_width(label) + 1))), style_columns())];
        if form.focus == focus {
            let typed = shown.cursor_spans_within(room, style_input(), style_input_cursor());
            let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
            spans.extend(typed);
            spans.push(Span::styled(" ".repeat(room.saturating_sub(typed_width)), style_input()));
        } else {
            spans.push(Span::styled(format!("{:<room$}", tail_of(&shown.text, room)), if dim { style_columns() } else { style_file() }));
        }
        Line::from(spans)
    };

    popup_body(
        f,
        popup_area,
        vec![
            Line::from(Span::styled(source_msg, style_title())),
            input_line,
            row(format!("{}: \u{25C2} {level} \u{25B8}", t!("Compression")), PACK_LEVEL_ROW, !compresses),
            row(format!("{} {}", check(form.separate), t!("One archive for each, named after it")), PACK_SEPARATE_ROW, false),
            row(format!("{} {}", check(form.move_after), t!("Then delete what went in, for good")), PACK_MOVE_ROW, false),
            field(labels[0], &form.leave_out, PACK_LEAVE_OUT_ROW, false, false),
            field(labels[1], &form.password, PACK_PASSWORD_ROW, true, !lockable),
            field(labels[2], &form.again, PACK_AGAIN_ROW, true, !lockable),
            // Two lines: the options' keys, then the dialog's.
            key_hints(t!("↑↓ - Option  Space - Change")),
            key_hints(&[kind.enter(), t!("Tab - Format"), t!("Esc - Cancel")].join("    ")),
        ],
    );
}

/// Alt+L: what is locked or unlocked, the destination directory, and the
/// password - twice to lock - shown as dots.
pub(super) fn render_lock_popup(f: &mut ratatui::Frame<'_>, area: Rect, form: &crate::app::LockForm) {
    use crate::app::{LOCK_AGAIN_ROW, LOCK_INTO_ROW, LOCK_PASSWORD_ROW};
    let popup_area = popup_rect(50, area);
    let title = if form.unlock { t!("Unlock with its password") } else { t!("Lock with a password") };
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {title} "), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    let width = popup_inner(popup_area).width as usize;
    let names: Vec<String> = form.sources.iter().map(|(source, is_dir)| if *is_dir { format!("{}/", shown_name(source)) } else { shown_name(source) }).collect();
    let labels = [t!("Into"), t!("Password"), t!("Again")];
    let label_width = labels.iter().map(|label| display_width(label)).max().unwrap_or(0) + 2;
    let room = width.saturating_sub(label_width);
    let field = |label: &str, input: &TextInput, focus: usize, secret: bool| {
        let shown = if secret { input.masked() } else { input.clone() };
        let mut spans = vec![Span::styled(format!("{label}:{}", " ".repeat(label_width.saturating_sub(display_width(label) + 1))), style_columns())];
        if form.focus == focus {
            let typed = shown.cursor_spans_within(room, style_input(), style_input_cursor());
            let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
            spans.extend(typed);
            spans.push(Span::styled(" ".repeat(room.saturating_sub(typed_width)), style_input()));
        } else {
            spans.push(Span::styled(format!("{:<room$}", tail_of(&shown.text, room)), style_file()));
        }
        Line::from(spans)
    };

    let mut lines = vec![
        Line::from(Span::styled(tail_of(&names.join(", "), width), style_title())),
        if form.wrong {
            Line::from(Span::styled(t!("Wrong password"), style_file()))
        } else {
            Line::from(Span::styled(if form.unlock { "" } else { t!("Encrypted in the age format, a directory as a .tar") }, style_columns()))
        },
        field(labels[0], &form.input, LOCK_INTO_ROW, false),
        field(labels[1], &form.password, LOCK_PASSWORD_ROW, true),
    ];
    if !form.unlock {
        lines.push(field(labels[2], &form.again, LOCK_AGAIN_ROW, true));
    }
    let enter = if form.unlock { t!("Enter - Unlock") } else { t!("Enter - Lock") };
    lines.push(key_hints(&[enter, t!("↑↓ - Field"), t!("Esc - Cancel")].join("    ")));
    popup_body(f, popup_area, lines);
}

/// An encrypted archive's password, asked when entering or reading it; the
/// previous one reported wrong when it was.
pub(super) fn render_password_popup(f: &mut ratatui::Frame<'_>, area: Rect, archive: &std::path::Path, input: &TextInput, wrong: bool) {
    let popup_area = popup_rect(30, area);
    let title = format!(" {} ", t!("Password"));
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);
    let width = popup_inner(popup_area).width as usize;
    let typed = input.masked().cursor_spans_within(width, style_input(), style_input_cursor());
    let typed_width: usize = typed.iter().map(|span| display_width(&span.content)).sum();
    let mut spans = typed;
    spans.push(Span::raw(" ".repeat(width.saturating_sub(typed_width))));
    let mut lines = vec![Line::from(Span::styled(t!("The password for \"{name}\":", name = shown_name(archive)), style_title())), Line::from(spans).style(style_input())];
    if wrong {
        lines.push(Line::from(Span::styled(t!("Wrong password"), style_file())));
    }
    lines.push(key_hints(&[t!("Enter - Open"), t!("Esc - Cancel")].join("    ")));
    popup_body(f, popup_area, lines);
}

pub(super) fn render_large_file_popup(f: &mut ratatui::Frame<'_>, area: Rect, large: &crate::app::LargeFile) {
    let name = shown_name(&large.path);
    let popup_area = popup_rect(30, area);
    let title = format!(" {} ", if large.dimensions.is_some() { t!("Large Picture") } else { t!("Large File") });
    let popup_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    // A picture also shows its dimensions: the figure beside them is its
    // decoded size, which says nothing of the file's size.
    let size = format_size(large.size);
    let message = match (large.dimensions, large.is_edit) {
        (Some((width, height)), true) => t!("Edit \"{name}\" ({width}x{height}, {size})?", name, width, height, size),
        (Some((width, height)), false) => t!("View \"{name}\" ({width}x{height}, {size})?", name, width, height, size),
        (None, true) => t!("Edit \"{name}\" ({size})?", name, size),
        (None, false) => t!("View \"{name}\" ({size})?", name, size),
    };
    let note = if large.dimensions.is_some() {
        t!("Decoding a picture this size needs that much memory.")
    } else {
        t!("Reading a file this large may take a while.")
    };
    popup_body(
        f,
        popup_area,
        vec![Line::from(Span::styled(message, style_title())), Line::from(Span::styled(note, style_file())), key_hints(t!("Y / Enter - Yes    N / Esc - No"))],
    );
}

pub(super) fn render_editor_save_popup(f: &mut ratatui::Frame<'_>, area: Rect) {
    let popup_area = popup_rect(25, area);
    let popup_block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Unsaved Changes")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());

    clear(f, popup_area);
    f.render_widget(popup_block, popup_area);

    popup_body(f, popup_area, vec![Line::from(Span::styled(t!("Save changes before closing?"), style_title())), key_hints(t!("Y - Save    N - Discard    Esc - Cancel"))]);
}

/// Every popup's share of the screen width, in percent: one width for all, so
/// moving between them does not jump.
pub(super) const POPUP_WIDTH: u16 = 60;

/// A popup `percent_y` of the screen's height and POPUP_WIDTH of its width,
/// centred over the panels and no taller, so the bars above and below always
/// show. Overflow wraps, shortens or scrolls inside it.
pub(super) fn popup_rect(percent_y: u16, area: Rect) -> Rect {
    let panels = screen_layout(area)[2];
    let width = area.width as usize * POPUP_WIDTH as usize / 100;
    let height = area.height as usize * percent_y as usize / 100;
    centered(panels, width.max(1), height.max(1))
}
