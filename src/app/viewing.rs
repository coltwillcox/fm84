//! F3: the viewer, and pictures decoded ahead of it.

use super::*;

/// A read-ahead's result: the picture and its status bar label, or nothing if
/// the file proved not to be one.
type Decoded = Option<(DynamicImage, String)>;

/// Pictures decoded around the current one, so stepping through a folder does
/// not pause to decode each.
///
/// Only decoded pictures are held, never file bytes: decoding is the slow part,
/// and decoded pictures are capped at IMAGE_MAX_SIDE, so two take a few
/// megabytes however large the files. The one just left is free to keep, being
/// decoded already, and the next is read on a thread, so a slow disk never
/// shows as a pause.
#[derive(Default)]
pub struct ImageCache {
    ready: Vec<(PathBuf, DynamicImage, String)>,
    /// The running read, and where it will deliver.
    pub(super) pending: Option<(PathBuf, Receiver<Decoded>)>,
    /// The last step's direction, so the right neighbour is read ahead.
    pub(super) forward: bool,
}

impl ImageCache {
    /// At most both neighbours: one behind, one ahead.
    const KEEP: usize = 2;

    /// The picture at `path`, already decoded - or being decoded, then waited
    /// for: decoding it again beside the read-ahead would only hold two copies
    /// at full size, and take as long.
    fn take(&mut self, path: &Path) -> Option<(DynamicImage, String)> {
        if let Some(at) = self.ready.iter().position(|(held, _, _)| held == path) {
            let (_, image, label) = self.ready.remove(at);
            return Some((image, label));
        }
        if self.pending.as_ref().is_some_and(|(wanted, _)| wanted == path) {
            let (_, receiver) = self.pending.take()?;
            return receiver.recv().ok().flatten();
        }
        None
    }

    fn keep(&mut self, path: PathBuf, image: DynamicImage, label: String) {
        self.ready.retain(|(held, _, _)| *held != path);
        self.ready.push((path, image, label));
        while self.ready.len() > Self::KEEP {
            self.ready.remove(0);
        }
    }

    fn holds(&self, path: &Path) -> bool {
        self.ready.iter().any(|(held, _, _)| held == path) || self.pending.as_ref().is_some_and(|(wanted, _)| wanted == path)
    }

    /// Start reading one, unless already here or on its way.
    fn request(&mut self, path: PathBuf) {
        if self.holds(&path) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let wanted = path.clone();
        std::thread::spawn(move || {
            let _ = sender.send(crate::viewer::decode_image(&wanted));
        });
        self.pending = Some((path, receiver));
    }

    /// Take delivery of anything finished. Called once a frame.
    pub fn collect(&mut self) {
        let Some((path, receiver)) = &self.pending else {
            return;
        };
        match receiver.try_recv() {
            Ok(Some((image, label))) => {
                let path = path.clone();
                self.pending = None;
                self.keep(path, image, label);
            }
            // Not a picture after all, or the thread is gone: stop waiting.
            Ok(None) | Err(TryRecvError::Disconnected) => self.pending = None,
            Err(TryRecvError::Empty) => {}
        }
    }

    fn clear(&mut self) {
        self.ready.clear();
        self.pending = None;
    }
}

/// A file big enough to ask about before opening.
pub struct LargeFile {
    pub path: PathBuf,
    pub is_edit: bool,
    /// The memory it will take once open.
    pub size: u64,
    /// Set for a picture, whose `size` is its decoded size, not its disk size -
    /// a small file can hold an enormous number of pixels.
    pub dimensions: Option<(u32, u32)>,
}

/// Where a scroll offset goes after the drawing resized, so the pane's middle
/// keeps showing the same part of the picture. `extent` is the pane's size
/// along the axis.
///
/// A drawing smaller than the pane is centred by the renderer, not scrolled, so
/// it has no offset - where such a drawing starts and lands.
pub(super) fn recentre(offset: usize, extent: usize, before: usize, after: usize) -> usize {
    if before == 0 || after <= extent {
        return 0;
    }
    // Where the pane's middle falls on the old drawing, as a fraction. A
    // fitting one was centred, so its middle was the picture's.
    let middle = if before <= extent { 0.5 } else { (offset as f64 + extent as f64 / 2.0) / before as f64 };
    let centre = middle * after as f64 - extent as f64 / 2.0;
    (centre.round().max(0.0) as usize).min(after - extent)
}

impl AppState {
    /// The file open in the viewer, if that is what is on screen.
    pub fn viewer(&self) -> Option<&ViewerState> {
        match &self.screen {
            Screen::Viewer(state) => Some(state),
            _ => None,
        }
    }

    pub fn viewer_mut(&mut self) -> Option<&mut ViewerState> {
        match &mut self.screen {
            Screen::Viewer(state) => Some(state),
            _ => None,
        }
    }

    pub fn is_viewing(&self) -> bool {
        matches!(self.screen, Screen::Viewer(_))
    }

    /// Open a file for viewing or editing, asking first when it is large enough
    /// that loading would noticeably stall.
    pub fn request_open(&mut self, file_path: PathBuf, is_edit: bool) {
        let size = match std::fs::metadata(&file_path) {
            // A pipe, socket or device: reading one can block forever, and
            // /dev/zero would pass the size check below and never end.
            Ok(metadata) if !metadata.is_file() => {
                self.display_error(t!("Not a regular file: {path}", path = file_path.display()));
                return;
            }
            Ok(metadata) => metadata.len(),
            Err(e) => {
                self.display_error(e.to_string());
                return;
            }
        };

        if size > self.options.large_file_bytes() {
            self.dialog = Some(Dialog::LargeFile(LargeFile {
                path: file_path,
                is_edit,
                size,
                dimensions: None,
            }));
            return;
        }

        // A picture's cost is its pixel count, which can be far from its file
        // size: a few hundred KB of PNG can unpack to hundreds of MB, unseen by
        // the check above. Reading the header costs a fraction of a
        // millisecond. The editor refuses binaries outright, so nothing is
        // decoded on that path.
        if !is_edit
            && let Some((dimensions, decoded)) = crate::viewer::image_cost(&file_path)
            && decoded > crate::constants::IMAGE_MAX_DECODED
        {
            self.dialog = Some(Dialog::LargeFile(LargeFile {
                path: file_path,
                is_edit,
                size: decoded,
                dimensions: Some(dimensions),
            }));
            return;
        }

        self.open_file(file_path, is_edit);
    }

    /// The large-file prompt's answer: load it anyway.
    pub fn confirm_large_file(&mut self) {
        if let Some(Dialog::LargeFile(large)) = self.dialog.take() {
            self.open_file(large.path, large.is_edit);
        }
    }

    fn open_file(&mut self, file_path: PathBuf, is_edit: bool) {
        let result = if is_edit { self.open_editor(file_path) } else { self.open_viewer(file_path) };
        if let Err(e) = result {
            self.display_error(e);
        }
    }

    pub fn open_viewer(&mut self, file_path: PathBuf) -> Result<(), String> {
        let decoded = if self.options.image_prefetch { self.image_cache.take(&file_path) } else { None };
        let mut state = crate::viewer::load_file_content(&file_path, decoded).map_err(|e| e.to_string())?;
        state.image_fill = self.options.image_fill;
        state.wrap = self.recall.viewer_wrap;

        // Only once the new one is in hand: a failed load used to leave the
        // open file alone, and still should. The replaced picture is already
        // decoded, so keeping it is free and makes stepping back as quick as
        // forward.
        if self.options.image_prefetch
            && let Screen::Viewer(previous) = std::mem::replace(&mut self.screen, Screen::Panels)
            && !super::time_machine::in_the_past(&previous)
            && let Some(image) = previous.image
        {
            self.image_cache.keep(previous.file_path, image, previous.syntax_name);
        }

        self.screen = Screen::Viewer(state);
        self.read_ahead();
        Ok(())
    }

    /// Take in a sound's waveform once its thread has decoded it. One that
    /// would not decode, though it began as a sound, is shown as its bytes.
    pub fn poll_audio(&mut self) {
        let Screen::Viewer(state) = &mut self.screen else {
            return;
        };
        let Some(loading) = &state.audio_loading else {
            return;
        };
        let decoded = match loading.receiver.try_recv() {
            Ok(decoded) => decoded,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
        };
        state.audio_loading = None;
        match decoded {
            Some(audio) => {
                state.syntax_name = crate::viewer::audio_label(&audio);
                state.audio = Some(Box::new(audio));
            }
            None => {
                state.syntax_name = t!("Binary").to_string();
                if state.mode == ViewMode::Audio {
                    state.mode = ViewMode::Hex;
                    state.total_lines = state.line_count();
                }
            }
        }
    }

    /// Redraw an image as ASCII whenever the viewer size or fit/fill choice
    /// needs a different width than drawn. Returns true if it did, so the
    /// caller can redraw.
    pub fn fit_viewer_image(&mut self) -> bool {
        let (width, height) = (self.drawn.viewer_viewport_width, self.drawn.viewer_viewport_height);
        let backgrounds = self.options.image_backgrounds;
        let Screen::Viewer(state) = &mut self.screen else {
            return false;
        };
        let Some(image) = &state.image else {
            return false;
        };
        if state.mode != ViewMode::Image || width == 0 || height == 0 {
            return false;
        }
        let (columns, rows) = crate::viewer::image_size_for(image, width, height, state.image_fill, state.image_zoom);
        // Rows as well as columns: a picture squashed to fit is one column wide
        // whatever the viewer's height, so only the row count shows the change.
        // Backgrounds too, since toggling them redraws at the same size -
        // whether they are filled records which way it was made.
        let drawn_with_backgrounds = !state.image_backgrounds.is_empty();
        if columns == state.image_columns && rows == state.image_lines.len() && backgrounds == drawn_with_backgrounds {
            return false;
        }

        let (was_columns, was_rows) = (state.image_columns, state.image_lines.len());
        (state.image_lines, state.image_colors, state.image_backgrounds) = crate::viewer::image_to_ascii(image, columns, rows, backgrounds);
        state.total_lines = state.line_count();
        state.image_columns = columns;
        // Keep the pane's middle in the middle. A zoom step that jumped to the
        // top left would defeat the point of zooming into a detail.
        state.horizontal_offset = recentre(state.horizontal_offset, width, was_columns, columns);
        state.scroll_offset = recentre(state.scroll_offset, height, was_rows, rows);
        // Positions in the old drawing mean nothing in the new one.
        state.selection = None;
        state.pan_from = None;
        true
    }

    /// Wrap the viewer's lines when wrapping is on and not yet done, or the
    /// width changed; unwrap when it stopped (X to a hexdump, or W). True if
    /// either happened, so the caller can redraw.
    pub fn fit_viewer_wrap(&mut self) -> bool {
        let width = self.drawn.viewer_viewport_width;
        let Screen::Viewer(state) = &mut self.screen else {
            return false;
        };
        if state.wrapping() {
            if width > 0 && state.rows_width != width {
                state.rewrap(width);
                return true;
            }
        } else if !state.rows.is_empty() {
            state.unwrap_rows();
            return true;
        }
        false
    }

    /// W in the viewer: toggle wrapping. Text only; the next opened file keeps
    /// this one's setting.
    pub fn viewer_toggle_wrap(&mut self) {
        let width = self.drawn.viewer_viewport_width;
        let Screen::Viewer(state) = &mut self.screen else {
            return;
        };
        if state.mode != ViewMode::Text {
            return;
        }
        state.wrap = !state.wrap;
        self.recall.viewer_wrap = state.wrap;
        if state.wrap && width > 0 {
            state.rewrap(width);
        } else {
            state.unwrap_rows();
        }
    }

    /// F on text: follow the growing file at its end, or stop.
    pub fn viewer_toggle_follow(&mut self) {
        let height = self.drawn.viewer_rows();
        if let Screen::Viewer(state) = &mut self.screen
            && state.mode == ViewMode::Text
            // A commit's version does not grow.
            && !super::time_machine::in_the_past(state)
        {
            state.follow = match state.follow {
                Some(_) => None,
                None => {
                    state.scroll_offset = state.total_lines.saturating_sub(height);
                    Some(crate::viewer::Follow::of(&state.file_path, state.content_lines.len()))
                }
            };
        }
    }

    /// Following, a few times a second: take in what was written since, and
    /// move the view to the end - only when something arrived, so a search or a
    /// look elsewhere stays put until then. A truncated file, or one replaced
    /// as when a log rotates, is reread from the start. A deleted one is
    /// dropped quietly, as tail -f does.
    pub fn poll_follow(&mut self) {
        const EVERY: Duration = Duration::from_millis(250);
        let (height, width) = (self.drawn.viewer_rows(), self.drawn.viewer_viewport_width);
        let Screen::Viewer(state) = &mut self.screen else {
            return;
        };
        let Some(follow) = &mut state.follow else {
            return;
        };
        if follow.checked.is_some_and(|checked| checked.elapsed() < EVERY) {
            return;
        }
        follow.checked = Some(Instant::now());
        let Ok(metadata) = std::fs::metadata(&state.file_path) else {
            return;
        };
        let size = metadata.len();
        let id = crate::viewer::file_id(&metadata);
        let replaced = follow.id != id;
        follow.id = id;
        if size < state.file_size || replaced {
            let Ok(mut fresh) = crate::viewer::load_file_content(&state.file_path, None) else {
                return;
            };
            if fresh.mode != ViewMode::Text {
                return;
            }
            (fresh.wrap, fresh.follow) = (state.wrap, state.follow.take());
            *state = fresh;
        } else if size > state.file_size {
            use std::io::{Read, Seek, SeekFrom};
            let mut added = Vec::new();
            let read = std::fs::File::open(&state.file_path).and_then(|mut file| {
                file.seek(SeekFrom::Start(state.file_size))?;
                file.take(size - state.file_size).read_to_end(&mut added)
            });
            if read.is_err() || added.is_empty() {
                return;
            }
            state.append(&added);
        } else {
            return;
        }
        if state.wrapping() && width > 0 {
            state.rewrap(width);
        }
        state.scroll_offset = state.total_lines.saturating_sub(height);
    }

    /// Toggle an image between fitting the viewer and filling it. The redraw
    /// happens in fit_viewer_image before the next frame.
    pub fn viewer_toggle_fill(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen
            && state.mode == ViewMode::Image
        {
            state.image_fill = !state.image_fill;
            // F also resets any zoom.
            state.image_zoom = crate::constants::IMAGE_ZOOM_NORMAL;
            state.scroll_offset = 0;
        }
    }

    /// Step an image along the zoom steps. The zoom scales whichever of Fit and
    /// Fill is shown, so F still defines 100%. fit_viewer_image rebuilds the
    /// drawing before the next frame.
    pub fn viewer_zoom(&mut self, closer: bool) {
        if let Screen::Viewer(state) = &mut self.screen
            && state.mode == ViewMode::Image
        {
            let steps = crate::constants::IMAGE_ZOOM_STEPS;
            // The current zoom's position among the steps.
            let at = steps.iter().position(|&percent| percent >= state.image_zoom).unwrap_or(steps.len() - 1);
            let next = if closer { (at + 1).min(steps.len() - 1) } else { at.saturating_sub(1) };
            state.image_zoom = steps[next];
        }
    }

    pub fn close_viewer(&mut self) {
        self.screen = Screen::Panels;
        self.close_find();
        // Nothing will be stepped to now, and these are the app's only decoded
        // pictures.
        self.image_cache.clear();
    }

    pub fn viewer_scroll_down(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen {
            let max = state.total_lines.saturating_sub(self.drawn.viewer_rows());
            state.scroll_offset = (state.scroll_offset + 1).min(max);
        }
    }

    pub fn viewer_scroll_up(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen {
            // Scrolled back from the end: no longer following.
            state.follow = None;
            state.scroll_offset = state.scroll_offset.saturating_sub(1);
        }
    }

    pub fn viewer_page_down(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen {
            let max = state.total_lines.saturating_sub(self.drawn.viewer_rows());
            state.scroll_offset = (state.scroll_offset + self.drawn.viewer_rows()).min(max);
        }
    }

    pub fn viewer_page_up(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen {
            state.follow = None;
            state.scroll_offset = state.scroll_offset.saturating_sub(self.drawn.viewer_rows());
        }
    }

    pub fn viewer_home(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen {
            state.follow = None;
            state.scroll_offset = 0;
            state.horizontal_offset = 0;
        }
    }

    pub fn viewer_scroll_left(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen {
            state.horizontal_offset = state.horizontal_offset.saturating_sub(1);
        }
    }

    pub fn viewer_copy(&mut self) {
        if let Some(text) = self.viewer().and_then(|state| state.selected_text()) {
            crate::utils::set_system_clipboard(&text);
            self.clipboard = text;
        }
    }

    /// Switch the viewer to its next mode: text, hexdump, and picture for an
    /// image. Reads the raw bytes on first need, so a text file only pays for
    /// them on demand.
    pub fn viewer_next_mode(&mut self) {
        let mut error = None;

        if let Screen::Viewer(state) = &mut self.screen {
            let next = state.next_mode();
            if next == ViewMode::Hex && state.bytes.is_empty() && state.file_size > 0 {
                match Self::viewer_bytes(state) {
                    Ok(bytes) => state.bytes = bytes,
                    Err(e) => error = Some(e),
                }
            }

            if error.is_none() {
                // Text for a file never decoded - a binary or image: built
                // lossily instead of leaving the pane blank.
                if next == ViewMode::Text && state.content_lines.is_empty() {
                    state.content_lines = String::from_utf8_lossy(&state.bytes).lines().map(str::to_string).collect();
                    if state.content_lines.is_empty() {
                        state.content_lines.push(String::new());
                    }
                    state.max_line_width = state.content_lines.iter().map(|line| crate::utils::line_display_width(line)).max().unwrap_or(0);
                }

                // One mode's wrapped rows mean nothing in another; the next
                // frame rewraps if needed.
                state.unwrap_rows();
                // Only text is followed.
                state.follow = None;
                state.mode = next;
                state.total_lines = state.line_count();
                // Positions in one mode's lines mean nothing in another's.
                state.selection = None;
                state.scroll_offset = state.scroll_offset.min(state.total_lines.saturating_sub(1));
                state.horizontal_offset = 0;
            }
        }

        if let Some(e) = error {
            self.display_error(e);
        }
    }

    /// Step to the next or previous picture in the panel this one came from.
    /// Non-pictures are skipped and the walk wraps, so a folder of photos can
    /// be browsed without leaving the viewer.
    pub fn viewer_step_image(&mut self, forward: bool) {
        let Some(showing) = self.viewer().map(|state| state.file_path.clone()) else {
            return;
        };
        let Some(going_to) = self.image_neighbour(&showing, forward) else {
            return;
        };

        // Carry over the viewing settings, so a folder can be stepped through
        // at one zoom.
        let carried = self.viewer().map(|state| (state.image_fill, state.image_zoom));
        self.image_cache.forward = forward;
        self.request_open(going_to, false);
        if let Screen::Viewer(state) = &mut self.screen
            && let Some((fill, zoom)) = carried
        {
            state.image_fill = fill;
            state.image_zoom = zoom;
        }
    }

    /// The picture before or after `showing` in its panel, wrapping. Pictures
    /// are recognised by header, not name: as the viewer decides everywhere, at
    /// a fraction of a millisecond per file.
    fn image_neighbour(&self, showing: &Path, forward: bool) -> Option<PathBuf> {
        let panel = self.panel(self.active_side);
        let (children, dir) = (&panel.children, &panel.dir);
        let files: Vec<PathBuf> = children.iter().filter(|item| !item.is_dir).map(|item| item.path_in(dir)).collect();
        let at = files.iter().position(|path| path == showing)?;

        let total = files.len();
        (1..=total)
            .find_map(|step| {
                let index = if forward { (at + step) % total } else { (at + total - step) % total };
                crate::viewer::image_cost(&files[index]).map(|_| index)
            })
            .map(|index| files[index].clone())
            .filter(|path| path != showing)
    }

    /// Start reading the picture beyond this one in the last step's direction.
    /// Nothing happens if F11 disables it, or the open file is not a picture.
    fn read_ahead(&mut self) {
        if !self.options.image_prefetch || !self.viewer_shows_image() {
            return;
        }
        let Some(showing) = self.viewer().map(|state| state.file_path.clone()) else {
            return;
        };
        if let Some(next) = self.image_neighbour(&showing, self.image_cache.forward) {
            self.image_cache.request(next);
        }
    }

    /// True while the viewer shows a picture, where dragging pans it instead of
    /// selecting the characters it is drawn with.
    pub fn viewer_shows_image(&self) -> bool {
        self.viewer().is_some_and(|state| state.mode == ViewMode::Image)
    }

    /// Grab a picture at the pointer, ready to pan it.
    pub fn viewer_pan_start(&mut self, column: u16, row: u16) {
        let content = self.drawn.viewer_content_area;
        if let Screen::Viewer(state) = &mut self.screen
            && content.contains(Position::new(column, row))
        {
            state.pan_from = Some(((column, row), (state.horizontal_offset, state.scroll_offset)));
        }
    }

    /// Pan the grabbed picture. It follows the pointer as paper follows a
    /// finger: moving right reveals what was off to the left, so the offset
    /// moves the other way. Both offsets move at once, the point of using the
    /// mouse.
    pub fn viewer_pan_to(&mut self, column: u16, row: u16) {
        let (width, height) = (self.drawn.viewer_viewport_width, self.drawn.viewer_rows());
        if let Screen::Viewer(state) = &mut self.screen
            && let Some(((from_column, from_row), (from_horizontal, from_vertical))) = state.pan_from
        {
            let moved_x = i64::from(column) - i64::from(from_column);
            let moved_y = i64::from(row) - i64::from(from_row);
            let furthest_x = state.image_columns.saturating_sub(width) as i64;
            let furthest_y = state.total_lines.saturating_sub(height) as i64;
            state.horizontal_offset = (from_horizontal as i64 - moved_x).clamp(0, furthest_x) as usize;
            state.scroll_offset = (from_vertical as i64 - moved_y).clamp(0, furthest_y) as usize;
        }
    }

    pub fn viewer_scroll_right(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen
            && !state.wrapping()
        {
            // Stop once the longest line's end reaches the right edge.
            let max = state.content_width().saturating_sub(self.drawn.viewer_viewport_width);
            state.horizontal_offset = (state.horizontal_offset + 1).min(max);
        }
    }

    /// Start the view at `offset`, from a scroll bar: a line down, or a column
    /// along. No further than the keys go.
    pub fn viewer_scroll_to(&mut self, vertical: bool, offset: usize) {
        let (height, width) = (self.drawn.viewer_rows(), self.drawn.viewer_viewport_width);
        if let Screen::Viewer(state) = &mut self.screen {
            if vertical {
                state.follow = None;
                state.scroll_offset = offset.min(state.total_lines.saturating_sub(height));
            } else if !state.wrapping() {
                state.horizontal_offset = offset.min(state.content_width().saturating_sub(width));
            }
        }
    }

    pub fn viewer_end(&mut self) {
        if let Screen::Viewer(state) = &mut self.screen {
            state.scroll_offset = state.total_lines.saturating_sub(self.drawn.viewer_rows());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture still being read ahead when opened is waited for, not decoded
    /// twice.
    #[test]
    fn a_picture_on_its_way_is_waited_for() {
        let dir = std::env::temp_dir().join(format!("fm84-read-ahead-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("dot.png");
        image::RgbImage::new(4, 4).save(&path).unwrap();
        let mut cache = ImageCache::default();
        cache.request(path.clone());
        let (image, _) = cache.take(&path).expect("the one on its way");
        assert_eq!((image.width(), image.height()), (4, 4));
        assert!(cache.pending.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Opened in a terminal too small to draw it, the viewer has no height yet:
    /// End and Page Down still stop on the last row, not one past it, which
    /// showed nothing once the terminal grew.
    #[test]
    fn the_end_is_a_row_before_the_viewer_is_drawn() {
        let path = std::env::temp_dir().join(format!("fm84-undrawn-{}.txt", std::process::id()));
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        let mut app_state = AppState::new();
        app_state.options = crate::options::Options::default();
        app_state.open_viewer(path.clone()).unwrap();
        assert_eq!(app_state.drawn.viewer_viewport_height, 0);
        let total = app_state.viewer().unwrap().total_lines;
        app_state.viewer_end();
        assert_eq!(app_state.viewer().unwrap().scroll_offset, total - 1);
        app_state.viewer_home();
        app_state.viewer_page_down();
        app_state.viewer_page_down();
        app_state.viewer_page_down();
        app_state.viewer_scroll_down();
        assert_eq!(app_state.viewer().unwrap().scroll_offset, total - 1);
        std::fs::remove_file(path).unwrap();
    }
}
