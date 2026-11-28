//! What replaces the panels: the viewer, the diff and the editor.

use super::*;

pub(super) fn render_viewer(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState) -> (usize, usize, Rect, Vec<ScrollBar>, Option<crate::minimap::Minimap>) {
    let mut bars = Vec::new();
    let mut minimap = None;
    let bar_style = app_state.options.scroll_bar;
    if let Some(viewer_state) = app_state.viewer() {
        let filename = shown_name(&viewer_state.file_path);
        let title = format!(" {} {} ", t!("View:"), filename);

        let border_block = Block::default()
            .title(Line::from(Span::styled(title, style_title())).centered())
            .borders(Borders::ALL)
            .border_type(crate::display::border_type())
            .border_style(style_border());

        let inner_area = border_block.inner(area);
        f.render_widget(border_block, area);

        // Hex rows carry their own offset, so they need no gutter, and line
        // numbers mean nothing beside a picture. F11 can turn it off for text
        // too.
        let no_gutter = viewer_state.mode != ViewMode::Text || !app_state.options.line_numbers;
        // Changes against HEAD, marked in the gutter's last column - its own
        // column with the numbers off.
        let marks = app_state.git_marks();
        // Wide enough for the last line's number - lines, not wrapped rows.
        let line_num_width = if no_gutter { u16::from(marks.is_some()) } else { (viewer_state.line_count().to_string().len() as u16).max(3) + 2 };

        let chunks = Layout::default().direction(Direction::Horizontal).constraints([Constraint::Length(line_num_width), Constraint::Min(0)]).split(inner_area);

        let viewport_height = inner_area.height as usize;
        // A picture or a waveform has nothing to map.
        let mappable = !matches!(viewer_state.mode, ViewMode::Image | ViewMode::Audio);
        let (text_area, map) = if mappable { make_room(chunks[1], viewer_state.total_lines, viewport_height, &app_state.options) } else { (chunks[1], None) };
        let start = viewer_state.scroll_offset;
        let end = (start + viewport_height).min(viewer_state.total_lines);
        // Line numbers, unless the gutter has zero width - then nothing must be
        // formatted.
        if !no_gutter {
            let num_width = (line_num_width as usize).saturating_sub(1);
            // A wrapped line is numbered on its first row only.
            let line_numbers: Vec<Line> = (start..end)
                .map(|index| {
                    let (line, from, _) = viewer_state.row(index);
                    let number = if from == 0 { (line + 1).to_string() } else { String::new() };
                    Line::from(Span::styled(format!("{number:>num_width$} "), style_columns()))
                })
                .collect();
            let line_number_para = Paragraph::new(line_numbers).style(Style::default().bg(crate::display::gutter()));
            f.render_widget(line_number_para, chunks[0]);
        }
        if let Some(marks) = marks {
            // A change runs down every row of a wrapped line; a removal above
            // or below marks the nearest row.
            let rows = (start..end).map(|index| {
                let (line, from, to) = viewer_state.row(index);
                let last_row = viewer_state.row(index + 1).0 != line || index + 1 >= viewer_state.total_lines;
                marks.get(line).copied().flatten().filter(|change| match change {
                    crate::app::Change::RemovedAbove => from == 0,
                    crate::app::Change::RemovedBelow => last_row || to == usize::MAX,
                    _ => true,
                })
            });
            draw_changes(f, chunks[0], rows);
        }

        // An image smaller than the viewer sits centred - always so for Fit.
        // Centred here instead of padded with spaces, which a copy would pick
        // up. Clicks map through this same area.
        let content_area = if viewer_state.mode == ViewMode::Image {
            centered(chunks[1], viewer_state.image_columns, viewer_state.total_lines)
        } else {
            text_area
        };

        if viewer_state.mode == ViewMode::Audio {
            match &viewer_state.audio {
                Some(audio) => draw_waveform(f, text_area, audio),
                None => {
                    let middle = Rect {
                        y: text_area.y + text_area.height / 2,
                        height: 1.min(text_area.height),
                        ..text_area
                    };
                    f.render_widget(Paragraph::new(t!("Reading the sound…")).alignment(Alignment::Center).style(style_columns()), middle);
                }
            }
            return (viewport_height, text_area.width as usize, text_area, bars, None);
        }

        // Render the content.
        // Both modes render from the same line text, so selection and copy
        // see exactly what is on screen.
        let selection = viewer_state.selected_range();
        // Not on a picture, whose characters only happen to be letters.
        let marking = app_state.find_shown && viewer_state.mode != ViewMode::Image;
        let needle = marking.then(|| app_state.find_needle()).flatten();
        // The line the last row came from, as characters, with its matches:
        // a wrapped line fills many rows, and a minified one can be
        // megabytes, so it is laid out once a frame, not once per row.
        let mut held: Option<LaidOut> = None;
        let content_lines: Vec<Line> = (start..end)
            .map(|index| {
                // The row's piece of its line - the whole line, unless
                // wrapping. Matches and selection are computed on the whole
                // line and cut to the piece, so one crossing rows shows on
                // both.
                let (line, row_from, row_to) = viewer_state.row(index);
                if held.as_ref().is_none_or(|(held_line, _, _)| *held_line != line) {
                    let whole = viewer_state.line_text(line);
                    let matches = needle.as_ref().map(|needle| needle.find_all(&whole)).unwrap_or_default();
                    held = Some((line, whole.chars().collect(), matches));
                }
                let (_, characters, matches) = held.as_ref().expect("held just above");
                let width = characters.len();
                let (row_from, row_to) = (row_from.min(width), row_to.min(width));
                let on_row = |from: usize, to: usize| {
                    let (from, to) = (from.clamp(row_from, row_to), to.clamp(row_from, row_to));
                    (from < to).then(|| (from - row_from, to - row_from))
                };
                let text: String = characters[row_from..row_to].iter().collect();
                let mut spans = match viewer_state.image_colors.get(line) {
                    Some(colors) if viewer_state.mode == ViewMode::Image => colored_spans(&text, colors, viewer_state.image_backgrounds.get(line).map(Vec::as_slice)),
                    _ => vec![Span::styled(text, style_file())],
                };
                // Matches are ordered and never overlap, so this row's are
                // found by bisection instead of scanning every match on the
                // line.
                let first = matches.partition_point(|&(_, to)| to <= row_from);
                for (from, to) in matches[first..].iter().take_while(|&&(from, _)| from < row_to).filter_map(|&(from, to)| on_row(from, to)) {
                    spans = overlay_range(spans, from, to, style_match());
                }

                if let Some(((first_line, first_col), (last_line, last_col))) = selection
                    && (first_line..=last_line).contains(&line)
                {
                    let to = if line == last_line { last_col.min(width) } else { width };
                    let from = if line == first_line { first_col.min(to) } else { 0 };
                    if let Some((from, to)) = on_row(from, to) {
                        spans = overlay_range(spans, from, to, style_selection());
                    }
                }
                Line::from(skip_columns(spans, viewer_state.horizontal_offset))
            })
            .collect();

        let content_para = Paragraph::new(content_lines).style(style_file());
        f.render_widget(content_para, content_area);

        let rows = Extent {
            content: viewer_state.total_lines,
            view: viewport_height,
            offset: viewer_state.scroll_offset,
        };
        bars.extend(vertical_bar(f, area, rows, bar_style));
        // Wrapped, every row fits, so there is nowhere to scroll.
        if !viewer_state.wrapping() {
            let columns = Extent {
                content: viewer_state.content_width(),
                view: text_area.width as usize,
                offset: viewer_state.horizontal_offset,
            };
            bars.extend(horizontal_bar(f, area, text_area, columns, bar_style));
        }
        if let Some(map) = map {
            // A wrapped line fills many rows, and a minified one can be
            // megabytes: it is laid out once for all the rows the map
            // samples, as above.
            let mut held: Option<(usize, Vec<char>)> = None;
            draw_minimap(f, &map, start, |index| {
                let (line, from, to) = viewer_state.row(index);
                if held.as_ref().is_none_or(|(held_line, _)| *held_line != line) {
                    held = Some((line, viewer_state.line_text(line).chars().collect()));
                }
                let (_, characters) = held.as_ref().expect("held just above");
                let piece: String = characters[from.min(characters.len())..to.min(characters.len())].iter().collect();
                let marked = needle.as_ref().is_some_and(|needle| !needle.find_all(&piece).is_empty());
                MapRow::of(&piece, usize::from(map.area.width), marked)
            });
            minimap = Some(map);
        }

        // The viewport is the whole pane even when an image is centred in part
        // of it: fit and fill use the space available.
        (viewport_height, text_area.width as usize, content_area, bars, minimap)
    } else {
        (0, 0, Rect::default(), bars, minimap)
    }
}

#[cfg(test)]
pub(super) fn timeline_for_test(width: usize, seconds: f64) -> String {
    timeline_text(width, seconds)
}

/// A sound's waveform across `area`, a column a stretch of the file: each
/// drawn from its lowest sample to its highest in half blocks, a line through
/// the middle where it is silent, and the louder part lit. The bottom row
/// marks the time, where there is room.
fn draw_waveform(f: &mut ratatui::Frame<'_>, area: Rect, audio: &crate::viewer::Audio) {
    let width = area.width as usize;
    let timeline = area.height >= 4;
    let rows = (area.height as usize).saturating_sub(usize::from(timeline));
    if width == 0 || rows == 0 {
        return;
    }
    // Half rows from the top: -1 at the bottom of the last, 1 at the top.
    let halves = rows * 2;
    let half_of = |level: f32| (((1.0 - level.clamp(-1.0, 1.0)) / 2.0) * (halves - 1) as f32).round() as usize;
    let middle = (halves - 1) / 2;
    let columns = audio.columns(width);
    let buffer = f.buffer_mut();
    for (x, &(low, high)) in columns.iter().enumerate() {
        let (top, bottom) = (half_of(high).min(middle), half_of(low).max(middle));
        let loud = high.abs().max(low.abs());
        for row in 0..rows {
            let (upper, lower) = (row * 2, row * 2 + 1);
            let lit = |half: usize| (top..=bottom).contains(&half);
            let glyph = match (lit(upper), lit(lower)) {
                (true, true) => "█",
                (true, false) => "▀",
                (false, true) => "▄",
                (false, false) => continue,
            };
            // Far from the middle is loud: lit in the title colour.
            let far = (row as f32 + 0.5 - rows as f32 / 2.0).abs() / (rows as f32 / 2.0);
            let colour = if loud < 0.01 {
                palette().columns
            } else if far > 0.6 {
                palette().title
            } else {
                palette().directory
            };
            let glyph = if loud < 0.01 { "─" } else { glyph };
            buffer[(area.x + x as u16, area.y + row as u16)].set_symbol(glyph).set_fg(colour);
        }
    }
    if timeline {
        f.render_widget(Paragraph::new(timeline_text(width, audio.seconds())).style(style_columns()), Rect { y: area.bottom() - 1, height: 1, ..area });
    }
}

/// The time along a waveform `width` columns wide: a mark every so many
/// columns, each with the time it stands at, the length at the end. Under a
/// minute, in seconds and tenths, as whole seconds would repeat.
fn timeline_text(width: usize, seconds: f64) -> String {
    let short = seconds < 60.0;
    let clock = |at: f64| if short { format!("{at:.1}s") } else { crate::viewer::clock(at) };
    let end = clock(seconds);
    let mut text = String::new();
    // A label every sixteen columns or so, while it fits before the end's.
    let step = 16;
    let mut column = 0;
    while column + step + end.len() < width {
        let label = format!("┆{}", clock(seconds * column as f64 / width as f64));
        text.push_str(&label);
        text.push_str(&" ".repeat(step - label.chars().count().min(step)));
        column += step;
    }
    let pad = width.saturating_sub(text.chars().count() + end.chars().count() + 1);
    text.push_str(&" ".repeat(pad));
    text.push_str(&end);
    text.push('┆');
    text
}

/// Shift+F3: both files side by side, each headed by its path, with `diff -y`'s
/// marks between: `|` changed, `<` left only, `>` right only. Differing lines
/// are shaded like a selection. Returns the rows shown, each side's text width,
/// and the scroll clamped to them.
pub(super) fn render_diff(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState) -> (usize, usize, usize, Option<crate::minimap::Minimap>) {
    let block = Block::default()
        .title(Line::from(Span::styled(format!(" {} ", t!("Compare")), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .border_style(style_border());
    let inner = block.inner(area);
    let Screen::Diff(state) = &app_state.screen else {
        return (0, 0, 0, None);
    };
    // A difference near the end is shown with the rows after it, not scrolled
    // past them: the last row stays at the bottom, as scrolling keeps it.
    let scroll = state.scroll_offset.min(state.rows.len().saturating_sub((inner.height as usize).saturating_sub(1)));
    f.render_widget(block, area);

    // The map beside both, under the paths row: the left file in its left half,
    // the right in its right, differences lit.
    let body = Rect {
        y: inner.y + 1,
        height: inner.height.saturating_sub(1),
        ..inner
    };
    let (body, map) = make_room(body, state.rows.len(), body.height as usize, &app_state.options);
    let inner = Rect { width: body.width, ..inner };
    let [left_area, marker_area, right_area] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(3), Constraint::Fill(1)]).areas(inner);
    let [_, marker_area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(marker_area);
    let height = inner.height.saturating_sub(1) as usize;
    let shown = &state.rows[scroll.min(state.rows.len())..(scroll + height).min(state.rows.len())];

    let markers: Vec<Line> = shown.iter().map(|row| Line::from(Span::styled(format!(" {} ", row.marker()), style_columns().add_modifier(Modifier::BOLD)))).collect();
    f.render_widget(Paragraph::new(markers), marker_area);

    let gutter_width = if app_state.options.line_numbers { (state.left.len().max(state.right.len()).to_string().len() as u16).max(3) + 1 } else { 0 };
    let mut text_width = 0;
    for (area, path, lines, is_left) in [(left_area, &state.left_path, &state.left, true), (right_area, &state.right_path, &state.right, false)] {
        let [header_area, body_area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        // A shortened path gains "...", so it keeps three columns fewer - or
        // the end of the file name was clipped.
        let width = header_area.width as usize;
        let header = match crate::utils::limit_path_string(path, width) {
            whole if display_width(&whole) <= width => whole,
            _ => crate::utils::limit_path_string(path, width.saturating_sub(3)),
        };
        f.render_widget(Paragraph::new(Line::from(Span::styled(header, style_title()))), header_area);

        let [gutter_area, text_area] = Layout::horizontal([Constraint::Length(gutter_width), Constraint::Min(0)]).areas(body_area);
        text_width = text_area.width as usize;
        let mut numbers = Vec::with_capacity(shown.len());
        let mut texts = Vec::with_capacity(shown.len());
        for row in shown {
            let line = if is_left { row.left } else { row.right };
            let style = if row.same || line.is_none() { style_file() } else { style_file().patch(style_selection()) };
            let number = line.map(|index| (index + 1).to_string()).unwrap_or_default();
            numbers.push(Line::from(Span::styled(format!("{number:>width$} ", width = (gutter_width as usize).saturating_sub(1)), style_columns())));
            let text = line.and_then(|index| lines.get(index)).map(|line| crate::utils::printable_line(line)).unwrap_or_default();
            texts.push(Line::from(skip_columns(vec![Span::raw(text)], state.horizontal_offset)).style(style));
        }
        if gutter_width > 0 {
            f.render_widget(Paragraph::new(numbers).style(Style::default().bg(crate::display::gutter())), gutter_area);
        }
        f.render_widget(Paragraph::new(texts), text_area);
    }
    if let Some(map) = map {
        draw_minimap(f, &map, scroll, |index| {
            let row = &state.rows[index];
            // Each file gets half the map's columns.
            let bands = usize::from(map.area.width / 2);
            let full = |lines: &[String], line: Option<usize>| line.and_then(|line| lines.get(line)).map_or_else(|| vec![0.0; bands], |text| crate::minimap::fullness(text, bands));
            let mut fill = full(&state.left, row.left);
            fill.extend(full(&state.right, row.right));
            MapRow {
                fill,
                mark: (!row.same).then(|| palette().selected_marker),
            }
        });
    }
    (height, text_width, scroll, map)
}

/// Returns how many rows fit, and the vertical and horizontal scroll that keep
/// the cursor visible.
pub(super) fn render_editor(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState, drawn: &mut Drawn) -> (usize, Option<(usize, usize)>) {
    if let Some(hex) = app_state.hex_edit() {
        return render_hex_editor(f, area, app_state, hex, drawn);
    }
    let line_numbers = app_state.options.line_numbers;
    let mut bars = Vec::new();
    let bar_style = app_state.options.scroll_bar;
    let (viewport_height, content_area, scrolls) = if let Screen::Editor(editor_state) = &app_state.screen {
        let filename = shown_name(&editor_state.file_path);
        let modified = if editor_state.modified { format!(" [{}]", t!("Modified")) } else { String::new() };
        let title = format!(" {} {}{} ", t!("Edit:"), filename, modified);

        let border_block = Block::default()
            .title(Line::from(Span::styled(title, style_title())).centered())
            .borders(Borders::ALL)
            .border_type(crate::display::border_type())
            .border_style(style_border());

        let inner_area = border_block.inner(area);
        f.render_widget(border_block, area);

        // The line number gutter's width. With numbers off it is zero, and
        // click mapping follows, since it reads the content area as drawn.
        let total_lines = editor_state.lines.len();
        let marks = app_state.git_marks();
        let line_num_width = if line_numbers { (total_lines.to_string().len() as u16).max(3) + 2 } else { u16::from(marks.is_some()) };

        let chunks = Layout::default().direction(Direction::Horizontal).constraints([Constraint::Length(line_num_width), Constraint::Min(0)]).split(inner_area);

        let viewport_height = inner_area.height as usize;
        let (text_area, map) = make_room(chunks[1], total_lines, viewport_height, &app_state.options);
        let start = editor_state.scroll_in_view(viewport_height);
        let end = (start + viewport_height).min(total_lines);
        let num_width = (line_num_width as usize).saturating_sub(1);

        // Render line numbers.
        let style_current_line = style_title().add_modifier(Modifier::BOLD);
        let numbers: Vec<Line> = (start..end)
            .map(|line_num| {
                let style = if line_num == editor_state.cursor_line { style_current_line } else { style_columns() };
                Line::from(Span::styled(format!("{:>width$} ", line_num + 1, width = num_width), style))
            })
            .collect();
        if line_numbers {
            let line_number_para = Paragraph::new(numbers).style(Style::default().bg(crate::display::gutter()));
            f.render_widget(line_number_para, chunks[0]);
        }
        if let Some(marks) = marks {
            draw_changes(f, chunks[0], (start..end).map(|line| marks.get(line).copied().flatten()));
        }

        // Auto-scroll to keep the cursor visible (off during mouse scrolling).
        let mut h_offset = editor_state.horizontal_offset;
        if editor_state.auto_scroll {
            // In columns, as skip_columns scrolls: a wide character takes two.
            let visual_cursor_col = crate::utils::display_column(&editor_state.lines[editor_state.cursor_line], editor_state.cursor_col);
            let viewport_width = text_area.width as usize;
            if visual_cursor_col < h_offset {
                h_offset = visual_cursor_col;
            }
            if visual_cursor_col >= h_offset + viewport_width {
                h_offset = visual_cursor_col - viewport_width + 1;
            }
        }

        // Syntax colours first, then the selection, then the cursor.
        let has_highlighting = !editor_state.highlighted_lines.is_empty();
        // Only marked: the syntax colours beneath stay for the terminal cursor,
        // unless show_cursor paints the cell for Classic.
        let cursor_style = Style::new().add_modifier(EDITOR_CURSOR);
        let selection = editor_state.selection();
        let needle = app_state.find_shown.then(|| crate::find::Needle::with(&app_state.recall.find_term, app_state.recall.find_regex).ok().flatten()).flatten();
        let mut content_lines: Vec<Line> = Vec::with_capacity(end - start);

        for (idx, line) in editor_state.lines[start..end].iter().enumerate() {
            let actual_line_idx = start + idx;

            let mut spans: Vec<Span<'static>> = if has_highlighting && actual_line_idx < editor_state.highlighted_lines.len() {
                editor_state.highlighted_lines[actual_line_idx].iter().map(|span| Span::styled(printable_line(&span.content), span.style)).collect()
            } else {
                vec![Span::styled(printable_line(line), style_file())]
            };

            for (from, to) in needle.as_ref().map(|needle| needle.find_all(line)).unwrap_or_default() {
                spans = overlay_range(spans, visual_column(line, from), visual_column(line, to), style_match());
            }

            if let Some(((first_line, first_col), (last_line, last_col))) = selection
                && (first_line..=last_line).contains(&actual_line_idx)
            {
                let from = if actual_line_idx == first_line { visual_column(line, first_col) } else { 0 };
                let to = if actual_line_idx == last_line { visual_column(line, last_col) } else { visual_column(line, line.chars().count()) };
                spans = overlay_range(spans, from, to, style_selection());
            }

            if actual_line_idx == editor_state.cursor_line {
                spans = place_cursor(spans, visual_column(line, editor_state.cursor_col), cursor_style);
            }

            content_lines.push(Line::from(skip_columns(spans, h_offset)));
        }

        let content_para = Paragraph::new(content_lines);
        f.render_widget(content_para, text_area);

        let rows = Extent {
            content: editor_state.lines.len(),
            view: viewport_height,
            offset: start,
        };
        bars.extend(vertical_bar(f, area, rows, bar_style));
        // One column past the widest line, for the cursor at its end; never
        // less than what shows, since the editor scrolls right as far as asked.
        let view = text_area.width as usize;
        let columns = Extent {
            content: (editor_state.widest_line() + 1).max(h_offset + view),
            view,
            offset: h_offset,
        };
        bars.extend(horizontal_bar(f, area, text_area, columns, bar_style));
        if let Some(map) = map {
            draw_minimap(f, &map, start, |index| {
                let line = &editor_state.lines[index];
                MapRow::of(line, usize::from(map.area.width), needle.as_ref().is_some_and(|needle| !needle.find_all(line).is_empty()))
            });
            drawn.minimap = Some(map);
        }

        (viewport_height, text_area, Some((start, h_offset)))
    } else {
        (0, Rect::default(), None)
    };

    drawn.editor_content_area = content_area;
    drawn.scroll_bars = bars;
    (viewport_height, scrolls)
}

/// F4 on a binary: the bytes as a hexdump, the cursor on a digit of one in the
/// hex column or on its character, and the other column showing which. Bytes
/// changed since the file was read or saved are lit. Sixteen to a row, or as
/// many of eight and four as fit.
fn render_hex_editor(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState, hex: &crate::app::HexEdit, drawn: &mut Drawn) -> (usize, Option<(usize, usize)>) {
    use crate::constants::HEX_OFFSET_DIGITS;
    use crate::viewer::hex_row_width;
    let Some(editor_state) = app_state.editor() else {
        return (0, None);
    };
    let filename = shown_name(&editor_state.file_path);
    let modified = if editor_state.modified { format!(" [{}]", t!("Modified")) } else { String::new() };
    let title = format!(" {} {}{} ", t!("Edit:"), filename, modified);
    let border_block = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .border_style(style_border());
    let inner = border_block.inner(area);
    f.render_widget(border_block, area);

    let width = inner.width as usize;
    let (per_line, digits) = [(16, HEX_OFFSET_DIGITS), (8, HEX_OFFSET_DIGITS), (4, HEX_OFFSET_DIGITS), (4, 0)]
        .into_iter()
        .find(|&(per_line, digits)| hex_row_width(per_line, digits) <= width)
        .unwrap_or((1, 0));
    let height = (inner.height as usize).max(1);
    let rows = hex.rows(per_line);
    let cursor_row = hex.cursor / per_line;
    let mut start = editor_state.scroll_offset;
    if editor_state.auto_scroll {
        start = start.min(cursor_row).max((cursor_row + 1).saturating_sub(height));
    }
    let start = start.min(rows.saturating_sub(height));
    let end = (start + height).min(rows);

    let changed = Style::new().fg(palette().title).add_modifier(Modifier::BOLD);
    let cursor = Style::new().add_modifier(EDITOR_CURSOR);
    let style_of = |index: usize| if hex.bytes[index] != hex.saved[index] { changed } else { style_file() };
    let lines: Vec<Line> = (start..end)
        .map(|row| {
            let offset = row * per_line;
            let mut spans = Vec::with_capacity(per_line * 3 + 4);
            if digits > 0 {
                spans.push(Span::styled(format!("{offset:0digits$x}  "), style_columns()));
            }
            for column in 0..per_line {
                if digits > 0 && column == per_line / 2 {
                    spans.push(Span::raw(" "));
                }
                let index = offset + column;
                let Some(byte) = hex.bytes.get(index) else {
                    spans.push(Span::raw("   "));
                    continue;
                };
                let style = style_of(index);
                let [high, low] = [byte >> 4, byte & 0x0f].map(|digit| char::from_digit(u32::from(digit), 16).unwrap_or('0').to_string());
                if index != hex.cursor {
                    spans.push(Span::styled(format!("{high}{low}"), style));
                } else if hex.in_text {
                    spans.push(Span::styled(format!("{high}{low}"), style.patch(style_selection())));
                } else {
                    let (first, second) = if hex.low_nibble { (style, style.patch(cursor)) } else { (style.patch(cursor), style) };
                    spans.push(Span::styled(high, first.patch(style_selection())));
                    spans.push(Span::styled(low, second.patch(style_selection())));
                }
                spans.push(Span::raw(" "));
            }
            spans.push(Span::styled(" |", style_columns()));
            for index in offset..(offset + per_line).min(hex.bytes.len()) {
                let byte = hex.bytes[index];
                let shown = if byte.is_ascii_graphic() || byte == b' ' { byte as char } else { '.' };
                let mut style = style_of(index);
                if index == hex.cursor {
                    style = style.patch(style_selection());
                    if hex.in_text {
                        style = style.patch(cursor);
                    }
                }
                spans.push(Span::styled(shown.to_string(), style));
            }
            spans.push(Span::styled("|", style_columns()));
            Line::from(spans)
        })
        .collect();
    f.render_widget(Paragraph::new(lines), inner);

    let rows_extent = Extent { content: rows, view: height, offset: start };
    drawn.scroll_bars = vertical_bar(f, area, rows_extent, app_state.options.scroll_bar).into_iter().collect();
    drawn.editor_content_area = inner;
    drawn.hex_per_line = per_line;
    drawn.hex_offset_digits = digits;
    drawn.minimap = None;
    (height, Some((start, 0)))
}

/// The git gutter's marks, one per row from the top of `gutter`, in its last
/// column (the space after a line number, or its own column): a bar beside
/// added or changed lines, and an edge line where lines were removed, coloured
/// like the panels' git marks.
fn draw_changes(f: &mut ratatui::Frame<'_>, gutter: Rect, rows: impl Iterator<Item = Option<crate::app::Change>>) {
    use crate::app::Change;
    if gutter.width == 0 {
        return;
    }
    let x = gutter.right() - 1;
    let buffer = f.buffer_mut();
    for (y, change) in (gutter.top()..gutter.bottom()).zip(rows) {
        let (glyph, colour) = match change {
            Some(Change::Added) => ("▎", palette().directory),
            Some(Change::Changed) => ("▎", palette().title),
            Some(Change::RemovedAbove) => ("▔", palette().rename_background),
            Some(Change::RemovedBelow) => ("▁", palette().rename_background),
            None => continue,
        };
        buffer[(x, y)].set_symbol(glyph).set_fg(colour).set_bg(crate::display::gutter());
    }
}

/// Alt+U: the active panel's entries as blocks sized by their space - outlined
/// in their colour, the chosen one heavier and filled, name and size inside
/// where they fit. Returns the drawn blocks, for arrows and clicks.
pub(super) fn render_treemap(f: &mut ratatui::Frame<'_>, area: Rect, app_state: &AppState) -> Vec<(crate::treemap::Tile, Rect)> {
    use crate::treemap::Tile;
    let side = app_state.active_side;
    let panel = app_state.panel(side);
    let total = app_state.space_map(side).map_or(0, |map| map.total);
    let counting = !app_state.workers.dir_sizing.is_empty() || !app_state.workers.dir_size_queue.is_empty();
    let figure = if counting { format!("{}…", format_size(total)) } else { format_size(total) };
    let name = Some(shown_name(&panel.dir)).filter(|name| !name.is_empty()).unwrap_or_else(|| printable_name(&panel.dir.to_string_lossy()));
    let title = format!(" {} {} · {} ", t!("Space map"), name, figure);
    let frame = Block::default()
        .title(Line::from(Span::styled(title, style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .border_style(style_border());
    let inner = frame.inner(area);
    f.render_widget(frame, area);

    let blocks = crate::treemap::layout(&app_state.treemap_sizes(), inner);
    if blocks.is_empty() {
        let empty = if counting { t!("Counting...") } else { t!("Nothing found") };
        f.render_widget(Paragraph::new(empty).alignment(Alignment::Center).style(style_file()), Rect::new(inner.x, inner.y + inner.height / 2, inner.width, 1.min(inner.height)));
        return blocks;
    }
    let cursor = panel.state.selected();
    let sizes = app_state.space_map(side).map(|map| map.sizes).unwrap_or_default();
    for &(tile, rect) in &blocks {
        let (color, name, size) = match tile {
            Tile::Entry(index) => {
                let Some(item) = panel.children.get(index) else { continue };
                let color = if item.is_dir { palette().directory } else { crate::display::file_style(item.leaf(), &item.extension).0 };
                let name = format!("{}{}", printable_name(&item.name_full), if item.is_dir { std::path::MAIN_SEPARATOR_STR } else { "" });
                let path = item.path_in(&panel.dir);
                let still = item.is_dir && app_state.dir_size_so_far(&path).is_some();
                let bytes = format_size(sizes.get(index).copied().unwrap_or(0));
                (color, name, if still { format!("{bytes}…") } else { bytes })
            }
            Tile::Rest(count, bytes) => (palette().directory_dark, format!("+{count}"), format_size(bytes)),
        };
        let chosen = matches!(tile, Tile::Entry(index) if Some(index) == cursor);
        let fill = if chosen { Style::default().bg(palette().selected_background) } else { Style::default() };
        // Too small to outline: a patch of colour.
        if rect.width < 3 || rect.height < 2 {
            let patch = if chosen { "█" } else { "▒" };
            for y in rect.top()..rect.bottom() {
                for x in rect.left()..rect.right() {
                    f.buffer_mut()[(x, y)].set_symbol(patch).set_style(Style::default().fg(color));
                }
            }
            continue;
        }
        let outline = Block::default()
            .borders(Borders::ALL)
            .border_type(if chosen { ratatui::widgets::BorderType::Thick } else { crate::display::border_type() })
            .border_style(Style::default().fg(color).add_modifier(if chosen { Modifier::BOLD } else { Modifier::empty() }))
            .style(fill);
        let room = outline.inner(rect);
        f.render_widget(outline, rect);
        let width = room.width as usize;
        let mut lines = vec![Line::from(Span::styled(tail_of(&name, width), Style::default().fg(color).add_modifier(Modifier::BOLD)))];
        if !size.is_empty() {
            lines.push(Line::from(Span::styled(tail_of(&size, width), style_file())));
        }
        if room.height > 0 {
            f.render_widget(Paragraph::new(lines).style(fill), room);
        } else if rect.width > 2 {
            // Room for the outline only: the name along its top.
            let top = Rect::new(rect.x + 1, rect.y, rect.width - 2, 1);
            f.render_widget(Paragraph::new(Span::styled(tail_of(&name, top.width as usize), Style::default().fg(color).add_modifier(Modifier::BOLD))), top);
        }
    }
    blocks
}
