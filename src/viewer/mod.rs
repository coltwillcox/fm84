//! F3: a file read for the viewer - as text, hexdump or picture - and the head
//! of one read for F12's preview.

use crate::constants::{CELL_ASPECT_FALLBACK, CELL_ASPECT_RANGE, HEX_BYTES_PER_LINE, HEX_OFFSET_DIGITS, IMAGE_COLOR_DROP_BITS, IMAGE_GLYPH_CONTRAST, IMAGE_MAX_OVERFLOW, IMAGE_MAX_SIDE, IMAGE_RAMP, IMAGE_ZOOM_NORMAL, PREVIEW_HEX_BYTES};
use image::DynamicImage;
use image::imageops::FilterType;
use ratatui::style::Color;
use ratatui::text::Span;
use std::fs::File;
use std::io::{Error, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use syntect::highlighting::{HighlightIterator, HighlightState, Highlighter, ThemeSet};
use syntect::parsing::{ParseState, ScopeStack, SyntaxSet};

mod audio;
mod hex;
mod highlight;
mod picture;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use self::audio::tests::wav_of as tests_wav_of;
pub use self::{audio::*, hex::*, highlight::*, picture::*};

/// What the viewer shows of a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode {
    Text,
    Hex,
    Image,
    /// A sound's waveform.
    Audio,
}

pub struct ViewerState {
    pub file_path: PathBuf,
    pub content_lines: Vec<String>,
    pub scroll_offset: usize,
    pub horizontal_offset: usize,
    pub total_lines: usize,
    pub file_size: u64,
    pub syntax_name: String,
    /// Raw contents, held only while hex mode or an image needs them.
    pub bytes: Vec<u8>,
    pub mode: ViewMode,
    /// (anchor, cursor) as (line, column) in the line *as rendered*, so hex and
    /// text modes need no separate handling.
    pub selection: Option<((usize, usize), (usize, usize))>,
    /// The longest rendered line, so horizontal scrolling stops at the
    /// content's end instead of running into empty space.
    pub max_line_width: usize,
    /// A decoded image, drawn as ASCII into `image_lines`.
    pub image: Option<DynamicImage>,
    /// A sound file's waveform. Boxed: few files viewed are sounds.
    pub audio: Option<Box<Audio>>,
    /// The sound being decoded on its own thread, until its waveform comes.
    pub audio_loading: Option<AudioLoading>,
    /// The ASCII drawing of `image`.
    pub image_lines: Vec<String>,
    /// The colour of each character in `image_lines`.
    pub image_colors: Vec<Vec<Color>>,
    /// The colour behind each character. Empty when the option is off, leaving
    /// the terminal showing through the glyphs' gaps and the picture's darker
    /// parts losing their colour.
    pub image_backgrounds: Vec<Vec<Color>>,
    /// The width `image_lines` was last drawn at; 0 before the first.
    pub image_columns: usize,
    /// Cover the whole viewer and scroll the overflow, instead of fitting.
    pub image_fill: bool,
    /// Where a pan drag began: the pointer and the starting offsets. A press
    /// sets it and each drag measures from it, so rounding cannot make the
    /// picture creep over a long drag.
    pub pan_from: Option<((u16, u16), (usize, usize))>,
    /// The zoom from + and -, as a percentage of the Fit or Fill size, so those
    /// still define 100%.
    pub image_zoom: u16,
    /// W: long lines wrap onto as many rows as needed instead of scrolling
    /// sideways. Text only - hexdumps and pictures have fixed widths.
    pub wrap: bool,
    /// The wrapped rows, each a line and the character range on that row; empty
    /// when not wrapping. Scrolling and `total_lines` count rows, while
    /// finding, selecting and copying use whole lines - so a copy never gains a
    /// screen-only break, and a word split across rows is still found.
    pub rows: Vec<(usize, usize, usize)>,
    /// The width `rows` were wrapped to; 0 when absent.
    pub rows_width: usize,
    /// F on text: follow the file as it grows, like tail -f.
    pub follow: Option<Follow>,
    /// Alt+Left and Alt+Right: the file's commits, once requested, and which is
    /// shown. Boxed: most viewed files are never stepped back through.
    pub history: Option<Box<History>>,
}

/// A file's git history, stepped through in the viewer.
#[derive(Debug, Default)]
pub struct History {
    /// Newest first.
    pub commits: Vec<crate::git::FileCommit>,
    /// The commit whose version is shown; None for the current file.
    pub at: Option<usize>,
}

/// Following a growing file: when it was last checked, and the bytes of a
/// character the file has not finished writing.
#[derive(Debug, Default)]
pub struct Follow {
    pub checked: Option<std::time::Instant>,
    pending: Vec<u8>,
    /// The followed file's identity, where the system provides one: a
    /// replacement (a rotated log) is read from its start.
    pub id: Option<(u64, u64)>,
    /// The most lines held while following: the size at the start, or
    /// FOLLOW_KEEP_LINES if larger. A log written for hours is trimmed from the
    /// top, like a terminal's scrollback, instead of held whole.
    keep: usize,
}

/// The fewest lines kept of a file that keeps growing.
pub const FOLLOW_KEEP_LINES: usize = 100_000;

impl Follow {
    /// Follow the file at `path`, now `lines` long, from its end.
    pub fn of(path: &Path, lines: usize) -> Self {
        Follow {
            id: std::fs::metadata(path).ok().and_then(|metadata| file_id(&metadata)),
            keep: lines.max(FOLLOW_KEEP_LINES),
            ..Default::default()
        }
    }
}

/// `metadata`'s file identity, where the system provides one.
pub fn file_id(metadata: &std::fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        None
    }
}

pub fn is_binary_file(path: &Path) -> Result<bool, Error> {
    let mut file = File::open(path)?;
    let mut buffer = [0; 512];
    let bytes_read = file.read(&mut buffer)?;
    Ok(looks_binary(&buffer[..bytes_read]))
}

/// Whether a file's head (its first 512 bytes at most) is not text.
fn looks_binary(head: &[u8]) -> bool {
    let head = &head[..head.len().min(512)];
    // Check for NUL bytes.
    if head.contains(&0) {
        return true;
    }
    // Check UTF-8 validity, allowing an incomplete sequence at the buffer's
    // end.
    match std::str::from_utf8(head) {
        Ok(_) => false,
        // error_len() is None for a truncated multi-byte sequence at the end.
        Err(e) => e.error_len().is_some(),
    }
}

/// Read a file into the viewer. `decoded` is a picture already decoded by the
/// read-ahead cache used when stepping through a folder, skipping the slow
/// part. The file is still read, since hex mode and the text fallback need the
/// bytes and reading is quick by comparison.
pub fn load_file_content(path: &Path, decoded: Option<(DynamicImage, String)>) -> Result<ViewerState, Error> {
    // Get metadata once (one stat).
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(Error::new(std::io::ErrorKind::InvalidInput, t!("Not a regular file: {path}", path = path.display())));
    }
    Ok(content_of(path, std::fs::read(path)?, decoded))
}

/// The viewer on `bytes`, the contents of `path` - on disk, or at a commit.
pub fn content_of(path: &Path, bytes: Vec<u8>, decoded: Option<(DynamicImage, String)>) -> ViewerState {
    content_as(path, bytes, decoded, true)
}

/// `content_of`, decoding a picture only when `pictures` allows - shown as
/// binary otherwise.
pub fn content_as(path: &Path, bytes: Vec<u8>, decoded: Option<(DynamicImage, String)>, pictures: bool) -> ViewerState {
    let file_size = bytes.len() as u64;

    // Check for binary first.
    if looks_binary(&bytes) {
        // An image opens as ASCII art, drawn once the viewer width is known.
        // Anything that fails to decode is shown as binary.
        if let Some((image, syntax_name)) = decoded.or_else(|| pictures.then(|| load_image(&bytes)).flatten()) {
            return ViewerState {
                file_path: path.to_path_buf(),
                content_lines: Vec::new(),
                scroll_offset: 0,
                horizontal_offset: 0,
                total_lines: 1,
                file_size,
                syntax_name,
                bytes,
                mode: ViewMode::Image,
                selection: None,
                max_line_width: 0,
                image: Some(image),
                audio: None,
                audio_loading: None,
                image_columns: 0,
                image_fill: false,
                pan_from: None,
                image_zoom: IMAGE_ZOOM_NORMAL,
                image_lines: Vec::new(),
                image_colors: Vec::new(),
                image_backgrounds: Vec::new(),
                wrap: false,
                rows: Vec::new(),
                rows_width: 0,
                follow: None,
                history: None,
            };
        }

        // A sound opens as its waveform, decoded on a thread - an hour's
        // MP3 takes seconds. One that fails to decode goes back to bytes.
        let format = sound_format(&bytes);
        let audio_loading = format.map(|_| load_audio_in_background(bytes.clone()));
        let (mode, syntax_name) = match format {
            Some(format) => (ViewMode::Audio, format.to_string()),
            None => (ViewMode::Hex, t!("Binary").to_string()),
        };
        return ViewerState {
            file_path: path.to_path_buf(),
            content_lines: Vec::new(),
            scroll_offset: 0,
            horizontal_offset: 0,
            total_lines: if format.is_some() { 1 } else { hex_line_count(&bytes) },
            file_size,
            syntax_name,
            bytes,
            mode,
            selection: None,
            max_line_width: 0,
            image: None,
            audio: None,
            audio_loading,
            image_columns: 0,
            image_fill: false,
            pan_from: None,
            image_zoom: IMAGE_ZOOM_NORMAL,
            image_lines: Vec::new(),
            image_colors: Vec::new(),
            image_backgrounds: Vec::new(),
            wrap: false,
            rows: Vec::new(),
            rows_width: 0,
            follow: None,
            history: None,
        };
    }

    // Load as text. Only the head was checked, so a non-UTF-8 byte further in
    // (a Latin-1 'é' in an otherwise ASCII file) can still appear. Strict
    // decoding rejected the whole file; instead it shows with a replacement
    // character, and X still shows the raw bytes.
    let content = match String::from_utf8(bytes) {
        Ok(content) => content,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    };
    let mut lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
    if content.ends_with('\n') {
        lines.push(String::new());
    }
    // An empty file still gets one blank line, as in the editor. Claiming a
    // line without holding one made the renderer slice past the end.
    if lines.is_empty() {
        lines.push(String::new());
    }
    let total_lines = lines.len();
    let max_line_width = lines.iter().map(|line| crate::utils::line_display_width(line)).max().unwrap_or(0);
    let syntax_name = detect_syntax(path);

    ViewerState {
        file_path: path.to_path_buf(),
        content_lines: lines,
        scroll_offset: 0,
        horizontal_offset: 0,
        total_lines,
        file_size,
        syntax_name,
        bytes: Vec::new(),
        mode: ViewMode::Text,
        selection: None,
        max_line_width,
        image: None,
        audio: None,
        audio_loading: None,
        image_columns: 0,
        image_fill: false,
        pan_from: None,
        image_zoom: IMAGE_ZOOM_NORMAL,
        image_lines: Vec::new(),
        image_colors: Vec::new(),
        image_backgrounds: Vec::new(),
        wrap: false,
        rows: Vec::new(),
        rows_width: 0,
        follow: None,
        history: None,
    }
}

/// What a preview shows: a file's head as lines, or a binary's raw bytes.
///
/// The bytes are passed raw instead of laid out here, since how many fit a row
/// is the pane's business - and the pane can resize without the cursor moving,
/// which is the only thing that would regather a preview.
pub enum Preview {
    Lines(Vec<String>),
    Bytes(Vec<u8>),
}

/// A file's head, capped in bytes and lines. Read lossily so a multi-byte
/// character cut at the cap cannot fail the whole preview.
pub fn load_preview(path: &Path, max_bytes: u64, max_lines: usize) -> Preview {
    // Checked first: the preview follows the cursor, so opening a named pipe
    // here would freeze the app just for passing over it.
    if !crate::fs_ops::is_regular_file(path) {
        return Preview::Lines(vec![t!("Not a regular file").to_string()]);
    }
    let binary = is_binary_file(path).unwrap_or(false);

    let Ok(file) = File::open(path) else {
        return unreadable_preview();
    };

    // A binary is read only as far as the hexdump can show; a text file keeps
    // its own cap, which the lines are counted against.
    let mut buffer = Vec::new();
    if file.take(if binary { PREVIEW_HEX_BYTES } else { max_bytes }).read_to_end(&mut buffer).is_err() {
        return unreadable_preview();
    }
    preview_of(buffer, max_lines)
}

pub fn unreadable_preview() -> Preview {
    Preview::Lines(vec![t!("Cannot read file").to_string()])
}

/// A preview of a file head read from anywhere - an archive, say: a binary's
/// hexdump, cut to what shows, or the text's lines.
pub fn preview_of(mut head: Vec<u8>, max_lines: usize) -> Preview {
    if looks_binary(&head) {
        head.truncate(PREVIEW_HEX_BYTES as usize);
        return Preview::Bytes(head);
    }
    Preview::Lines(String::from_utf8_lossy(&head).lines().take(max_lines).map(|line| line.to_string()).collect())
}

impl ViewerState {
    /// Append what was written to the file since it was read: the possibly
    /// unfinished last line continues. A character split by the read waits for
    /// the rest of it.
    pub fn append(&mut self, bytes: &[u8]) {
        self.file_size += bytes.len() as u64;
        let Some(follow) = &mut self.follow else { return };
        follow.pending.extend_from_slice(bytes);
        let whole = match std::str::from_utf8(&follow.pending) {
            Ok(_) => follow.pending.len(),
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => follow.pending.len(),
        };
        let text = String::from_utf8_lossy(&follow.pending[..whole]).into_owned();
        follow.pending.drain(..whole);
        if text.is_empty() {
            return;
        }
        // Lines as first read: split at each newline, dropping a Windows
        // ending's carriage return.
        let carried = self.content_lines.pop().unwrap_or_default() + &text;
        let from = self.content_lines.len();
        self.content_lines.extend(carried.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()));
        let widest = self.content_lines[from..].iter().map(|line| crate::utils::line_display_width(line)).max().unwrap_or(0);
        self.max_line_width = self.max_line_width.max(widest);
        let over = self.content_lines.len().saturating_sub(follow.keep);
        if over > 0 {
            self.content_lines.drain(..over);
            // The selection moves up with its lines, and goes with them.
            self.selection = self.selection.and_then(|(anchor, cursor)| {
                let up = |(line, col): (usize, usize)| line.checked_sub(over).map(|line| (line, col));
                Some((up(anchor)?, up(cursor)?))
            });
            self.scroll_offset = self.scroll_offset.saturating_sub(over);
            // Rows refer to lines by index, which has shifted: rewrapped by
            // whoever wraps.
            self.rows.clear();
            self.rows_width = 0;
            self.total_lines = self.line_count();
        }
        if self.rows.is_empty() {
            self.total_lines = self.line_count();
        }
    }

    /// The selection in document order, or None when empty.
    pub fn selected_range(&self) -> Option<((usize, usize), (usize, usize))> {
        let (anchor, cursor) = self.selection?;
        if anchor == cursor {
            return None;
        }
        Some(if anchor < cursor { (anchor, cursor) } else { (cursor, anchor) })
    }

    /// The selected text, from the lines as drawn.
    pub fn selected_text(&self) -> Option<String> {
        let ((first_line, first_col), (last_line, last_col)) = self.selected_range()?;

        let mut text = String::new();
        for index in first_line..=last_line {
            let characters: Vec<char> = self.line_text(index).chars().collect();
            let to = if index == last_line { last_col.min(characters.len()) } else { characters.len() };
            let from = if index == first_line { first_col.min(to) } else { 0 };

            if index > first_line {
                text.push('\n');
            }
            text.extend(&characters[from..to]);
        }
        Some(text)
    }

    /// A line as the viewer draws it, in the active mode.
    pub fn line_text(&self, index: usize) -> String {
        match self.mode {
            ViewMode::Hex => {
                let offset = index * HEX_BYTES_PER_LINE;
                let stop = (offset + HEX_BYTES_PER_LINE).min(self.bytes.len());
                hex_line(offset, self.bytes.get(offset..stop).unwrap_or(&[]))
            }
            ViewMode::Image => self.image_lines.get(index).cloned().unwrap_or_default(),
            ViewMode::Audio => String::new(),
            ViewMode::Text => self.content_lines.get(index).map(|line| crate::utils::printable_line(line)).unwrap_or_default(),
        }
    }

    /// Lines in the active mode; at least one, so there is always a row to
    /// draw.
    pub fn line_count(&self) -> usize {
        match self.mode {
            ViewMode::Hex => hex_line_count(&self.bytes),
            ViewMode::Image => self.image_lines.len().max(1),
            ViewMode::Audio => 1,
            ViewMode::Text => self.content_lines.len().max(1),
        }
    }

    /// The widest row's columns, which bound sideways scrolling: a hexdump's
    /// rows are all one width, and a picture is as wide as drawn.
    pub fn content_width(&self) -> usize {
        match self.mode {
            ViewMode::Hex => crate::constants::HEX_LINE_WIDTH,
            ViewMode::Image => self.image_columns,
            ViewMode::Audio => 0,
            ViewMode::Text => self.max_line_width,
        }
    }

    /// Whether lines are wrapped onto rows: W is on, and it is text.
    pub fn wrapping(&self) -> bool {
        self.wrap && self.mode == ViewMode::Text
    }

    /// Screen row `index`, as the line it shows and that line's character
    /// range. Without wrapping, a row is a whole line.
    pub fn row(&self, index: usize) -> (usize, usize, usize) {
        match self.rows.last() {
            None => (index, 0, usize::MAX),
            Some(&last) => self.rows.get(index).copied().unwrap_or(last),
        }
    }

    /// The screen row holding character `col` of `line`.
    pub fn row_of(&self, line: usize, col: usize) -> usize {
        if self.rows.is_empty() {
            return line;
        }
        self.rows.partition_point(|&(row_line, from, _)| (row_line, from) <= (line, col)).saturating_sub(1)
    }

    /// The text position under `column` of screen row `row`, as line and
    /// character - where a click lands. Columns, not characters, from the row's
    /// start and past the scroll: a wide character takes two, both mapping to
    /// it.
    pub fn position_at(&self, row: usize, column: usize) -> (usize, usize) {
        let (line, from, to) = self.row(row.min(self.total_lines.saturating_sub(1)));
        let text: Vec<char> = self.line_text(line).chars().collect();
        let (wanted, end) = (column + self.horizontal_offset, to.min(text.len()));
        let (mut index, mut used) = (from.min(end), 0);
        while index < end {
            let width = crate::utils::char_display_width(text[index]);
            if used + width > wanted {
                break;
            }
            used += width;
            index += 1;
        }
        (line, index)
    }

    /// Wrap every line to rows `width` wide, keeping the top line at the top.
    pub fn rewrap(&mut self, width: usize) {
        let (line, from, _) = self.row(self.scroll_offset);
        let rows: Vec<(usize, usize, usize)> = (0..self.line_count()).flat_map(|index| wrap_ranges(&self.line_text(index), width).into_iter().map(move |(from, to)| (index, from, to))).collect();
        self.rows = rows;
        self.rows_width = width;
        self.total_lines = self.rows.len().max(1);
        self.horizontal_offset = 0;
        self.scroll_offset = self.row_of(line, from).min(self.total_lines.saturating_sub(1));
    }

    /// Back to one row per line, keeping the top line at the top.
    pub fn unwrap_rows(&mut self) {
        if self.rows.is_empty() {
            return;
        }
        let (line, _, _) = self.row(self.scroll_offset);
        self.rows.clear();
        self.rows_width = 0;
        self.total_lines = self.line_count();
        self.scroll_offset = line;
    }

    /// The mode X switches to: for an image or a sound the picture first, then
    /// its bytes as text and hex.
    pub fn next_mode(&self) -> ViewMode {
        match self.mode {
            ViewMode::Image | ViewMode::Audio => ViewMode::Text,
            ViewMode::Text => ViewMode::Hex,
            ViewMode::Hex if self.image.is_some() => ViewMode::Image,
            ViewMode::Hex if self.audio.is_some() || self.audio_loading.is_some() => ViewMode::Audio,
            ViewMode::Hex => ViewMode::Text,
        }
    }
}

/// Where a line breaks to fit `width` columns, as character ranges: after a
/// space within reach, and mid-word only for a word wider than a row. Always at
/// least one, so an empty line still gets a row.
pub fn wrap_ranges(text: &str, width: usize) -> Vec<(usize, usize)> {
    let width = width.max(1);
    let characters: Vec<char> = text.chars().collect();
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < characters.len() {
        let (mut end, mut used, mut after_space) = (start, 0, None);
        while end < characters.len() {
            let cell = unicode_width::UnicodeWidthChar::width(characters[end]).unwrap_or(0);
            // At least one character per row, however wide, so it advances.
            if used + cell > width && end > start {
                break;
            }
            used += cell;
            if characters[end] == ' ' {
                after_space = Some(end + 1);
            }
            end += 1;
        }
        if end < characters.len()
            && let Some(after_space) = after_space
        {
            end = after_space;
        }
        ranges.push((start, end));
        start = end;
    }
    if ranges.is_empty() {
        ranges.push((0, 0));
    }
    ranges
}
