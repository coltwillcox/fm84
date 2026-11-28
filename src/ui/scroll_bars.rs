//! Scroll bars for the viewer and editor, drawn on the frame's border so the
//! text keeps all its room. Each shows only when the content does not fit,
//! and is returned for clicks and drags to hit.

use super::*;
pub(super) use crate::scroll_bar::{Extent, ScrollBar, thumb};

/// A bar down the right border of `frame`, between its corners.
pub(super) fn vertical_bar(f: &mut ratatui::Frame<'_>, frame: Rect, extent: Extent, style: ScrollBarStyle) -> Option<ScrollBar> {
    if frame.width == 0 || frame.height < 3 {
        return None;
    }
    let track = Rect::new(frame.right() - 1, frame.y + 1, 1, frame.height - 2);
    draw(f, ScrollBar { track, vertical: true, extent }, style)
}

/// A bar along the bottom border of `frame`, under the columns of `under`:
/// the text, not the line numbers.
pub(super) fn horizontal_bar(f: &mut ratatui::Frame<'_>, frame: Rect, under: Rect, extent: Extent, style: ScrollBarStyle) -> Option<ScrollBar> {
    if frame.height == 0 || under.width == 0 {
        return None;
    }
    let track = Rect::new(under.x, frame.bottom() - 1, under.width, 1);
    draw(f, ScrollBar { track, vertical: false, extent }, style)
}

/// The thumb, on the border line as its track, in F11's style and the title
/// colour. None when everything fits.
fn draw(f: &mut ratatui::Frame<'_>, bar: ScrollBar, style: ScrollBarStyle) -> Option<ScrollBar> {
    let length = if bar.vertical { bar.track.height } else { bar.track.width };
    let (start, thumb_length) = thumb(length as usize, bar.extent)?;
    let (down, along) = style.thumbs();
    let symbol = if bar.vertical { down } else { along };
    let buffer = f.buffer_mut();
    for cell in start as u16..(start + thumb_length) as u16 {
        let (x, y) = if bar.vertical { (bar.track.x, bar.track.y + cell) } else { (bar.track.x + cell, bar.track.y) };
        buffer[(x, y)].set_symbol(symbol).set_style(style_title());
    }
    Some(bar)
}
