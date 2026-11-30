//! F11's Animation, drawn over a frame drawn without it: the cursor bar sliding
//! to its row, a directory's rows appearing in turn with a beam on the newest,
//! a job's new rows glowing, and popups wiping open from the middle. The app
//! does the timing; this only paints.

use super::*;
use crate::app::{BriefGrid, Motion, PopupKind, ease_out};
use ratatui::buffer::Buffer;
use ratatui::style::Color;
use std::time::Instant;

/// How a side's table is to be drawn, worked out beforehand.
pub(super) struct PanelMotion {
    /// The first visible entry, and how many are visible.
    offset: usize,
    entries: usize,
    /// How many rows are up, from the top.
    shown: usize,
    /// The row the sliding cursor bar is on, the table drawn without its own;
    /// None when it has arrived.
    bar: Option<u16>,
}

impl PanelMotion {
    /// Whether the table draws its own cursor this frame.
    pub(super) fn table_cursor(&self) -> bool {
        self.bar.is_none()
    }
}

/// How `side`'s table animates this frame, with `entries` rows visible from
/// `offset`.
pub(super) fn panel_motion(app_state: &AppState, side: Side, offset: usize, entries: usize, motion: &mut Motion, now: Instant) -> PanelMotion {
    let still = PanelMotion { offset, entries, shown: entries, bar: None };
    if !app_state.options.animation {
        return still;
    }
    let panel = app_state.panel(side);
    let shown = motion.booted_rows(side, &panel.dir, entries, now);
    let renaming = app_state.active_side == side && matches!(app_state.dialog, Some(Dialog::Rename(_)));
    // The tree draws its own cursor, and the rename field sits at the cursor:
    // neither slides, and the next move starts fresh.
    let Some(selected) = panel.state.selected().filter(|_| panel.tree.is_none() && !renaming && entries > 0) else {
        motion.forget_cursor(side);
        return PanelMotion { offset, entries, shown, bar: None };
    };
    let to = selected.saturating_sub(offset).min(entries - 1) as u16;
    let row = motion.cursor_row(side, to, now).round() as u16;
    PanelMotion {
        offset,
        entries,
        shown,
        bar: (row != to).then_some(row.min(entries as u16 - 1)),
    }
}

/// The animations over `side`'s table, just drawn in `inner` - heading first,
/// then the rows `moving` was computed for - with `cursor` as the cursor's
/// style.
pub(super) fn animate_panel(f: &mut ratatui::Frame<'_>, inner: Rect, app_state: &AppState, side: Side, moving: &PanelMotion, cursor: Style, now: Instant) {
    if !app_state.options.animation {
        return;
    }
    let (offset, entries) = (moving.offset, moving.entries);
    let row_area = |row: usize| Rect::new(inner.x, inner.y + 1 + row as u16, inner.width, 1).intersection(inner);
    let buffer = f.buffer_mut();
    if let Some(bar) = moving.bar {
        buffer.set_style(row_area(usize::from(bar)), cursor);
    }

    // The last copy or move's new rows, glowing and fading.
    if let Some(flash) = &app_state.flash
        && let Some(glow) = flash.glow(now)
    {
        let panel = app_state.panel(side);
        for (row, child) in panel.children.iter().skip(offset).take(entries).enumerate() {
            if !child.is_parent() && flash.paths.contains(&child.path_in(&panel.dir)) {
                tint(buffer, row_area(row), palette().title, glow * 0.7, glow > 0.5);
            }
        }
    }

    // Still appearing: rows not yet up are blank, with a beam on the newest.
    if moving.shown < entries {
        for row in moving.shown..entries {
            blank(buffer, row_area(row));
        }
        let beam = row_area(moving.shown.saturating_sub(1));
        tint(buffer, beam, palette().title, 0.35, true);
        for x in beam.left()..beam.right() {
            buffer[(x, beam.y)].set_fg(palette().title);
        }
    }
}

/// How a side's brief view is to be drawn, worked out beforehand.
pub(super) struct BriefMotion {
    /// How many entries are up, in order down the columns.
    shown: usize,
    /// The cell, column then row, the sliding cursor is in, the view drawn
    /// without its own; None when it has arrived.
    bar: Option<(u16, u16)>,
}

impl BriefMotion {
    /// Whether the view draws its own cursor this frame.
    pub(super) fn own_cursor(&self) -> bool {
        self.bar.is_none()
    }
}

/// How `side`'s brief view, laid out as `grid`, animates this frame - as
/// `panel_motion` for the full view.
pub(super) fn brief_motion(app_state: &AppState, side: Side, grid: &BriefGrid, motion: &mut Motion, now: Instant) -> BriefMotion {
    let panel = app_state.panel(side);
    let entries = grid.shown(panel.children.len());
    if !app_state.options.animation {
        return BriefMotion { shown: entries, bar: None };
    }
    let shown = motion.booted_rows(side, &panel.dir, entries, now);
    let renaming = app_state.active_side == side && matches!(app_state.dialog, Some(Dialog::Rename(_)));
    let Some(selected) = panel.state.selected().filter(|&selected| !renaming && (grid.start..grid.start + entries).contains(&selected)) else {
        motion.forget_cursor(side);
        return BriefMotion { shown, bar: None };
    };
    let slot = selected - grid.start;
    let to = ((slot / grid.rows) as u16, (slot % grid.rows) as u16);
    let (across, down) = motion.cursor_cell(side, to, now);
    let at = (across.round() as u16, down.round() as u16);
    BriefMotion { shown, bar: (at != to).then_some(at) }
}

/// The animations over `side`'s brief view, just drawn as `grid`: the sliding
/// cursor, a job's new entries glowing, and entries still appearing - as
/// `animate_panel` does for the full view, cell by cell.
pub(super) fn animate_brief(f: &mut ratatui::Frame<'_>, app_state: &AppState, side: Side, grid: &BriefGrid, moving: &BriefMotion, cursor: Style, now: Instant) {
    if !app_state.options.animation {
        return;
    }
    let panel = app_state.panel(side);
    let entries = grid.shown(panel.children.len());
    let buffer = f.buffer_mut();
    if let Some((across, down)) = moving.bar {
        buffer.set_style(grid.cell(usize::from(across) * grid.rows + usize::from(down)), cursor);
    }
    if let Some(flash) = &app_state.flash
        && let Some(glow) = flash.glow(now)
    {
        for (slot, child) in panel.children.iter().skip(grid.start).take(entries).enumerate() {
            if !child.is_parent() && flash.paths.contains(&child.path_in(&panel.dir)) {
                tint(buffer, grid.cell(slot), palette().title, glow * 0.7, glow > 0.5);
            }
        }
    }
    if moving.shown < entries {
        for slot in moving.shown..entries {
            blank(buffer, grid.cell(slot));
        }
        let beam = grid.cell(moving.shown.saturating_sub(1));
        tint(buffer, beam, palette().title, 0.35, true);
        for x in beam.left()..beam.right() {
            buffer[(x, beam.y)].set_fg(palette().title);
        }
    }
}

/// The popup drawn over `before`, the frame beneath it, opened so far: rows
/// hidden from the middle out, and a beam along the open edges. The popup is
/// whatever its drawing changed, so every popup opens this way, whatever its
/// shape.
pub(super) fn wipe_popup(f: &mut ratatui::Frame<'_>, before: &Buffer, app_state: &AppState, motion: &mut Motion, now: Instant) {
    let buffer = f.buffer_mut();
    let area = changed(before, buffer);
    let kind = area.and(popup_kind(app_state));
    let (Some(area), Some(open)) = (area, motion.popup_open(kind, now)) else {
        return;
    };
    if open >= 1.0 {
        return;
    }
    let shown = ((f64::from(area.height) * ease_out(open)).ceil() as u16).clamp(1, area.height);
    let top = area.y + (area.height - shown) / 2;
    let bottom = top + shown;
    for y in (area.top()..area.bottom()).filter(|&y| y < top || y >= bottom) {
        for x in area.left()..area.right() {
            buffer[(x, y)] = before[(x, y)].clone();
        }
    }
    for y in [top, bottom - 1] {
        for x in area.left()..area.right() {
            buffer[(x, y)].set_symbol("━").set_fg(palette().title).set_bg(base_background()).modifier = Modifier::BOLD;
        }
    }
}

/// Which popup is showing, so a new one wipes open and a redrawn one does not.
fn popup_kind(app_state: &AppState) -> Option<PopupKind> {
    if app_state.workers.job.is_some() {
        Some(PopupKind::Job)
    } else if app_state.error.is_some() {
        Some(PopupKind::Error)
    } else {
        app_state.dialog.as_ref().filter(|dialog| dialog.is_popup()).map(|dialog| PopupKind::Dialog(std::mem::discriminant(dialog)))
    }
}

/// The smallest area holding every cell that differs between `before` and
/// `after`.
fn changed(before: &Buffer, after: &Buffer) -> Option<Rect> {
    if before.area != after.area {
        return None;
    }
    let area = after.area;
    let (mut left, mut top, mut right, mut bottom) = (u16::MAX, u16::MAX, 0, 0);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if before[(x, y)] != after[(x, y)] {
                (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
            }
        }
    }
    (left < right).then(|| Rect::new(left, top, right - left, bottom - top))
}

/// An area reset to blank.
fn blank(buffer: &mut Buffer, area: Rect) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buffer[(x, y)];
            cell.reset();
            if let Some(background) = crate::display::background() {
                cell.set_bg(background);
            }
        }
    }
}

/// An area's background moved `amount` towards `colour`, and bold too when
/// `bold`.
fn tint(buffer: &mut Buffer, area: Rect, colour: Color, amount: f64, bold: bool) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buffer[(x, y)];
            let under = if matches!(cell.bg, Color::Reset) { base_background() } else { cell.bg };
            cell.set_bg(blend(under, colour, amount));
            if bold {
                cell.modifier.insert(Modifier::BOLD);
            }
        }
    }
}

/// The bottom layer: the theme's background, or its own where the terminal's
/// shows through.
fn base_background() -> Color {
    crate::display::background().unwrap_or(palette().background)
}

/// `from` moved `amount` (0 to 1) towards `to`. Non-RGB colours - the
/// terminal's own - switch past halfway.
pub(super) fn blend(from: Color, to: Color, amount: f64) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    match (from, to) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * amount).round() as u8;
            Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
        }
        _ if amount > 0.5 => to,
        _ => from,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_blend_from_one_to_the_other() {
        let (black, white) = (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255));
        assert_eq!(blend(black, white, 0.0), black);
        assert_eq!(blend(black, white, 1.0), white);
        assert_eq!(blend(black, white, 0.5), Color::Rgb(128, 128, 128));
        assert_eq!(blend(Color::Reset, white, 0.2), Color::Reset);
        assert_eq!(blend(Color::Reset, white, 0.8), white);
    }

    #[test]
    fn the_change_a_popup_made_is_found() {
        let area = Rect::new(0, 0, 20, 10);
        let before = Buffer::empty(area);
        let mut after = before.clone();
        assert_eq!(changed(&before, &after), None);
        after[(3, 2)].set_symbol("x");
        after[(8, 6)].set_symbol("y");
        assert_eq!(changed(&before, &after), Some(Rect::new(3, 2, 6, 5)));
    }
}
