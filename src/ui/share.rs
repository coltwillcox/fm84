//! Alt+Q and Alt+Shift+Q popups: the code a phone scans, the address it opens,
//! and the progress of the download or upload.

use super::*;
use crate::app::{ClipboardStatus, ClipboardView, ReceiveView, RemoteView, ShareStatus, ShareView};
use ratatui::style::Color;

/// Light modules around the code, which a camera needs to find its edges.
const QUIET: usize = 2;

/// Blank rows between the title and the code.
const MARGIN: usize = 1;

/// Alt+Q: the code, then the download's name, the address, the status and the
/// key that stops it.
pub(super) fn render_share_popup(f: &mut ratatui::Frame<'_>, area: Rect, view: &ShareView) {
    let name = t!("Scan to download {name}", name = printable_name(&view.serving.name));
    let status = match &view.status {
        ShareStatus::Waiting => t!("Waiting for the download…").to_string(),
        ShareStatus::Sending { to, sent } => match view.serving.total {
            Some(total) => t!("Sending to {to}: {sent} of {total}", to, sent = format_size(*sent), total = format_size(total)),
            None => t!("Sending to {to}: {sent}", to, sent = format_size(*sent)),
        },
        ShareStatus::Done(to) => t!("Sent to {to}", to),
        ShareStatus::Failed(message) => t!("Cannot share: {e}", e = printable_name(message)),
    };
    // Once sent it keeps answering - a phone may ask again - until Esc; only a
    // failed server is finished.
    let finished = matches!(view.status, ShareStatus::Failed(_));
    let hint = keys(finished, view.addresses.len(), t!("Esc - Stop sharing"));
    let url = numbered(view.url(), view.chosen, view.addresses.len());
    render_code_popup(f, area, t!("Share over the network"), &view.code, [name, url, status], &hint);
}

/// Alt+Shift+Q: the code, then the target directory, the address, what has
/// arrived or is arriving, and the key that stops it.
pub(super) fn render_receive_popup(f: &mut ratatui::Frame<'_>, area: Rect, view: &ReceiveView) {
    let dir = view.receiving.dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| view.receiving.dir.display().to_string());
    let into = t!("Scan to send files into {dir}", dir = printable_name(&dir));
    let status = if let Some(message) = &view.failed {
        t!("Cannot receive: {e}", e = printable_name(message))
    } else if let Some((_, name, got, size)) = view.coming.first() {
        let receiving = t!("Receiving {name}: {got} of {size}", name = printable_name(name), got = format_size(*got), size = format_size(*size));
        // More than one at once: how many more.
        match view.coming.len() {
            1 => receiving,
            count => format!("{receiving} (+{})", count - 1),
        }
    } else if let Some((name, reason)) = &view.lost {
        t!("Not received {name}: {reason}", name = printable_name(name), reason = printable_name(reason))
    } else if view.received > 0 {
        t!("Files received: {count} ({size})", count = view.received, size = format_size(view.received_bytes))
    } else {
        t!("Waiting for files…").to_string()
    };
    let hint = keys(view.failed.is_some(), view.addresses.len(), t!("Esc - Stop receiving"));
    let url = numbered(view.url(), view.chosen, view.addresses.len());
    render_code_popup(f, area, t!("Receive from a phone"), &view.code, [into, url, status], &hint);
}

/// Alt+V: the code, then its purpose, the address, the last event and the key
/// that stops it.
pub(super) fn render_phone_clipboard_popup(f: &mut ratatui::Frame<'_>, area: Rect, view: &ClipboardView) {
    let status = match &view.status {
        ClipboardStatus::Waiting => t!("Waiting for the phone…").to_string(),
        ClipboardStatus::Received(text) => t!("On the clipboard: {text}", text = printable_name(text)),
        ClipboardStatus::Saved(name) => t!("Saved as {name}", name = printable_name(name)),
        ClipboardStatus::Taken => t!("The phone took the clipboard").to_string(),
        ClipboardStatus::Failed(message) => t!("Cannot share: {e}", e = printable_name(message)),
    };
    let finished = matches!(view.status, ClipboardStatus::Failed(_));
    let hint = keys(finished, view.addresses.len(), t!("Esc - Stop sharing"));
    let url = numbered(view.url(), view.chosen, view.addresses.len());
    render_code_popup(f, area, t!("Clipboard with a phone"), &view.code, [t!("Scan to share the clipboard").to_string(), url, status], &hint);
}

/// Alt+W: the code, then its purpose, the address, whether a phone has
/// connected, and the keys that hide or stop it.
pub(super) fn render_remote_popup(f: &mut ratatui::Frame<'_>, area: Rect, view: &RemoteView) {
    let status = match (&view.failed, view.phone) {
        (Some(message), _) => t!("Cannot share: {e}", e = printable_name(message)),
        (None, Some(phone)) => t!("Driven from {phone}", phone),
        (None, None) => t!("Waiting for the phone…").to_string(),
    };
    let hint = keys(view.failed.is_some(), view.addresses.len(), t!("Esc - Hide    S - Stop the remote"));
    let url = numbered(view.url(), view.chosen, view.addresses.len());
    render_code_popup(f, area, t!("Remote control"), &view.code, [t!("Scan to drive fm84 from the phone").to_string(), url, status], &hint);
}

/// The keys under a code: Esc to close it once finished, or to stop it, with
/// Tab first when there is another address.
fn keys(finished: bool, addresses: usize, stop: &str) -> String {
    match (finished, addresses > 1) {
        (true, _) => t!("Esc - Close").to_string(),
        (false, true) => format!("{}    {}", t!("Tab - Another address"), stop),
        (false, false) => stop.to_string(),
    }
}

/// The address, and which of the machine's it is when there are several.
fn numbered(url: String, chosen: usize, count: usize) -> String {
    if count > 1 { format!("{url}  {}/{count}", chosen + 1) } else { url }
}

/// A popup with a QR code: `title` above, the code a row below, then `text`
/// (purpose, address, status) and `hint`'s keys. Full screen, not over the
/// panels: an address's code needs more rows than a panel popup has. A
/// terminal too small shows only the address, to type in.
fn render_code_popup(f: &mut ratatui::Frame<'_>, area: Rect, title: &str, code: &(usize, Vec<bool>), text: [String; 3], hint: &str) {
    let (modules_wide, modules) = (&code.0, &code.1);
    let side = modules_wide + 2 * QUIET;
    // Two rows of modules per row of text, as half blocks.
    let code_rows = side.div_ceil(2);

    let width = (area.width as usize * POPUP_WIDTH as usize / 100).max(side + 4).min(area.width as usize);
    let inner_width = width.saturating_sub(4);
    let hints = hint_rows(&[hint], inner_width);
    // The code, a blank row below the title. Then the text and keys - with a
    // blank row above and one before the keys, if the screen has the rows: an
    // 80x24 terminal fits the code but not those.
    let code_height = MARGIN + code_rows;
    let roomy = |rows: usize| 5 + hints.len() + rows + 2 <= area.height as usize;
    let shows_code = area.width as usize >= side + 4 && 3 + hints.len() + code_height + 2 <= area.height as usize;
    let spaced = if shows_code { roomy(code_height) } else { roomy(1) };
    let text_rows = 3 + hints.len() + if spaced { 2 } else { 0 };
    let height = (if shows_code { code_height } else { 1 }) + text_rows + 2;
    let popup_area = centered(area, width, height);
    let block = Block::default()
        .title(Line::from(Span::styled(format!(" {title} "), style_title())).centered())
        .borders(Borders::ALL)
        .border_type(crate::display::border_type())
        .style(style_border());
    clear(f, popup_area);
    f.render_widget(block, popup_area);
    let inner = popup_area.inner(Margin { vertical: 1, horizontal: 2 });
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let mut lines = Vec::new();
    if shows_code {
        // Black on white, whatever the theme: best for cameras.
        let (dark, light) = (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255));
        let module = |row: usize, column: usize| -> bool {
            let (row, column) = (row.wrapping_sub(QUIET), column.wrapping_sub(QUIET));
            row < *modules_wide && column < *modules_wide && modules[row * modules_wide + column]
        };
        let left = inner.x + (inner.width.saturating_sub(side as u16)) / 2;
        let buffer = f.buffer_mut();
        for text_row in 0..code_rows.min((inner.height as usize).saturating_sub(MARGIN)) {
            for column in 0..side {
                let (top, bottom) = (module(text_row * 2, column), module(text_row * 2 + 1, column));
                let cell = &mut buffer[(left + column as u16, inner.y + (MARGIN + text_row) as u16)];
                cell.set_symbol("▀").set_fg(if top { dark } else { light }).set_bg(if bottom { dark } else { light });
            }
        }
    } else {
        lines.push(Line::from(Span::styled(cut_to(t!("Too small for the code: type the address on the phone"), inner_width), style_columns())).centered());
    }
    if spaced {
        lines.push(Line::from(""));
    }
    let [what, url, status] = text;
    lines.push(Line::from(Span::styled(cut_to(&what, inner_width), style_file())).centered());
    lines.push(Line::from(Span::styled(cut_to(&url, inner_width), style_title().add_modifier(Modifier::BOLD))).centered());
    lines.push(Line::from(Span::styled(cut_to(&status, inner_width), style_columns())).centered());
    if spaced {
        lines.push(Line::from(""));
    }
    lines.extend(hints);
    // Under the code, which is drawn straight into the cells.
    let above = if shows_code { code_height as u16 } else { 0 };
    f.render_widget(
        Paragraph::new(lines),
        Rect {
            y: inner.y + above,
            height: inner.height.saturating_sub(above),
            ..inner
        },
    );
}
