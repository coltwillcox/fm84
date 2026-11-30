//! F11's Animation: the cursor sliding between rows, a directory's rows
//! appearing in turn as a CRT warms up, popups opening with a scanline wipe,
//! and a copy or move's new rows flashing once. Only the timing is here; the UI
//! draws the frames, keeping what it last drew in `Motion`.

use super::*;

/// How long the cursor takes to slide.
pub const SLIDE: Duration = Duration::from_millis(90);
/// The longest a directory takes to appear, however many rows.
pub const BOOT: Duration = Duration::from_millis(220);
/// The longest a row waits for the one above, for a short listing.
const BOOT_ROW: Duration = Duration::from_millis(12);
/// How long a popup takes to wipe open.
pub const WIPE: Duration = Duration::from_millis(140);
/// How long a job's new rows glow before fading.
pub const FLASH: Duration = Duration::from_millis(700);
/// The frame interval while anything moves: about 60 a second.
pub const FRAME: Duration = Duration::from_millis(16);
/// The interval otherwise, waiting for keys.
pub const IDLE: Duration = Duration::from_millis(100);
/// The most rows a flash remembers - copying a whole tree names more than a
/// panel shows.
const FLASH_MOST: usize = 10_000;

/// Progress from 0 to 1 of something `started` and lasting `length`.
pub fn progress(started: Instant, length: Duration, now: Instant) -> f64 {
    if length.is_zero() {
        return 1.0;
    }
    (now.saturating_duration_since(started).as_secs_f64() / length.as_secs_f64()).min(1.0)
}

/// Fast at first, settling at the end, like a thrown thing coming to rest.
pub fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// The cursor sliding to a row.
#[derive(Clone, Copy, Debug)]
pub struct Slide {
    /// Where it started, possibly between rows if it was already moving.
    from: f64,
    to: u16,
    started: Instant,
}

impl Slide {
    /// Its row at `now`.
    pub fn at(&self, now: Instant) -> f64 {
        let t = ease_out(progress(self.started, SLIDE, now));
        self.from + (f64::from(self.to) - self.from) * t
    }

    fn done(&self, now: Instant) -> bool {
        progress(self.started, SLIDE, now) >= 1.0
    }
}

/// A listing appearing a row at a time.
#[derive(Clone, Copy, Debug)]
pub struct Boot {
    started: Instant,
    rows: usize,
}

impl Boot {
    /// How long each row waits for the one above.
    fn step(&self) -> Duration {
        let share = BOOT / self.rows.max(1) as u32;
        share.min(BOOT_ROW)
    }

    /// How many rows are up at `now`, from the top.
    pub fn shown(&self, now: Instant) -> usize {
        let step = self.step().as_secs_f64();
        if step == 0.0 {
            return self.rows;
        }
        let elapsed = now.saturating_duration_since(self.started).as_secs_f64();
        ((elapsed / step) as usize + 1).min(self.rows)
    }

    fn done(&self, now: Instant) -> bool {
        self.shown(now) >= self.rows
    }
}

/// What the animations last drew, kept by the UI between frames in `Drawn` like
/// everything it draws.
#[derive(Default, Debug)]
pub struct Motion {
    /// The row each side's cursor was last drawn on, from the top of its
    /// entries.
    cursor_rows: [Option<u16>; 2],
    slides: [Option<Slide>; 2],
    /// In the brief view, the cell each side's cursor was last drawn in -
    /// column then row - and its slide there, across and down.
    cursor_cells: [Option<(u16, u16)>; 2],
    cell_slides: [Option<(Slide, Slide)>; 2],
    /// The directory each side last appeared in, so a new one boots.
    booted: [Option<PathBuf>; 2],
    boots: [Option<Boot>; 2],
    /// The visible popup, and when its wipe began.
    popup: Option<(PopupKind, Instant)>,
}

/// Tells popups apart, so a new one wipes in and a redrawn one - with typing or
/// a rising count - does not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopupKind {
    Dialog(std::mem::Discriminant<Dialog>),
    Job,
    Error,
}

impl Motion {
    /// The row to draw `side`'s cursor on, now that it is at `to`: sliding from
    /// where it was last drawn, possibly between rows, or `to` itself when
    /// there is nothing to slide from, as in a newly entered directory.
    pub fn cursor_row(&mut self, side: Side, to: u16, now: Instant) -> f64 {
        // From the brief view, nothing to slide from.
        self.cursor_cells[side as usize] = None;
        self.cell_slides[side as usize] = None;
        let last = self.cursor_rows[side].replace(to);
        match (last, self.slides[side]) {
            // Moved again mid-slide: start from wherever it got to.
            (Some(last), Some(slide)) if last != to => {
                self.slides[side] = Some(Slide { from: slide.at(now), to, started: now });
            }
            (Some(last), None) if last != to => {
                self.slides[side] = Some(Slide { from: f64::from(last), to, started: now });
            }
            _ => {}
        }
        match self.slides[side] {
            Some(slide) if !slide.done(now) => slide.at(now),
            _ => {
                self.slides[side] = None;
                f64::from(to)
            }
        }
    }

    /// As `cursor_row`, in the brief view's columns: the cell - column, then
    /// row - to draw `side`'s cursor in, now that it is at `to`, sliding across
    /// and down at once from where it was last drawn.
    pub fn cursor_cell(&mut self, side: Side, to: (u16, u16), now: Instant) -> (f64, f64) {
        let side = side as usize;
        // From the full view, nothing to slide from.
        self.cursor_rows[side] = None;
        self.slides[side] = None;
        let last = self.cursor_cells[side].replace(to);
        match (last, self.cell_slides[side]) {
            (Some(last), Some((across, down))) if last != to => {
                self.cell_slides[side] = Some((Slide { from: across.at(now), to: to.0, started: now }, Slide { from: down.at(now), to: to.1, started: now }));
            }
            (Some(last), None) if last != to => {
                self.cell_slides[side] = Some((Slide { from: f64::from(last.0), to: to.0, started: now }, Slide { from: f64::from(last.1), to: to.1, started: now }));
            }
            _ => {}
        }
        match self.cell_slides[side] {
            Some((across, down)) if !across.done(now) => (across.at(now), down.at(now)),
            _ => {
                self.cell_slides[side] = None;
                (f64::from(to.0), f64::from(to.1))
            }
        }
    }

    /// The cursor was drawn somewhere not to slide from - another directory, a
    /// tree, a rename - so the next move starts fresh.
    pub fn forget_cursor(&mut self, side: Side) {
        self.cursor_rows[side] = None;
        self.slides[side] = None;
        self.cursor_cells[side] = None;
        self.cell_slides[side] = None;
    }

    /// How many of `side`'s `rows` are up, the panel now in `dir`: all, unless
    /// it just arrived and they are still appearing.
    pub fn booted_rows(&mut self, side: Side, dir: &Path, rows: usize, now: Instant) -> usize {
        if self.booted[side].as_deref() != Some(dir) {
            self.booted[side] = Some(dir.to_path_buf());
            self.boots[side] = (rows > 1).then_some(Boot { started: now, rows });
            self.forget_cursor(side);
        }
        match self.boots[side] {
            // The listing grew while appearing, as one still loading does.
            Some(mut boot) if !boot.done(now) => {
                boot.rows = boot.rows.max(rows);
                self.boots[side] = Some(boot);
                boot.shown(now).min(rows)
            }
            _ => {
                self.boots[side] = None;
                rows
            }
        }
    }

    /// How far open the visible popup is, from 0 to 1; a new one of `kind`
    /// starts closed. None with no popup.
    pub fn popup_open(&mut self, kind: Option<PopupKind>, now: Instant) -> Option<f64> {
        let Some(kind) = kind else {
            self.popup = None;
            return None;
        };
        let started = match self.popup {
            Some((was, started)) if was == kind => started,
            _ => {
                self.popup = Some((kind, now));
                now
            }
        };
        Some(progress(started, WIPE, now))
    }

    /// Whether anything is still moving and wants the next frame soon.
    pub fn moving(&self, now: Instant) -> bool {
        self.slides.iter().flatten().any(|slide| !slide.done(now)) || self.boots.iter().flatten().any(|boot| !boot.done(now)) || self.popup.is_some_and(|(_, started)| progress(started, WIPE, now) < 1.0)
    }
}

/// A copy or move's new rows, glowing briefly once it is done.
pub struct Flash {
    pub paths: HashSet<PathBuf>,
    pub started: Instant,
}

impl Flash {
    /// The glow's brightness at `now`, from 1 down; None once over.
    pub fn glow(&self, now: Instant) -> Option<f64> {
        let t = progress(self.started, FLASH, now);
        (t < 1.0).then(|| 1.0 - ease_out(t))
    }
}

impl AppState {
    /// The rows a finished job made, from its journal, to flash.
    pub(super) fn flash_done(&mut self, did: &[Done]) {
        if !self.options.animation {
            return;
        }
        let paths: HashSet<PathBuf> = did
            .iter()
            .filter_map(|done| match done {
                Done::Copied { to, .. } | Done::Moved { to, .. } => Some(to.clone()),
                Done::Trashed { .. } | Done::MadeDir { .. } => None,
            })
            .take(FLASH_MOST)
            .collect();
        if !paths.is_empty() {
            self.flash = Some(Flash { paths, started: Instant::now() });
        }
    }

    /// How long to wait for keys before redrawing: one frame while anything
    /// moves, so it is smooth, longer otherwise. A finished flash is dropped
    /// here.
    pub fn frame_wait(&mut self) -> Duration {
        let now = Instant::now();
        if self.flash.as_ref().is_some_and(|flash| flash.glow(now).is_none()) {
            self.flash = None;
        }
        // The POST screen counts memory up, frame by frame.
        if self.post.is_some() {
            return FRAME;
        }
        if self.options.animation && (self.flash.is_some() || self.drawn.motion.moving(now)) { FRAME } else { IDLE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_slides_to_its_row_and_stays() {
        let mut motion = Motion::default();
        let start = Instant::now();
        assert_eq!(motion.cursor_row(Side::Left, 3, start), 3.0, "nowhere to slide from at first");
        let first = motion.cursor_row(Side::Left, 10, start);
        assert_eq!(first, 3.0, "sets off from where it was");
        let halfway = motion.cursor_row(Side::Left, 10, start + SLIDE / 2);
        assert!(halfway > 3.0 && halfway < 10.0, "between the two: {halfway}");
        assert_eq!(motion.cursor_row(Side::Left, 10, start + SLIDE), 10.0, "there once the slide is over");
        assert!(!motion.moving(start + SLIDE));
        // The other side has its own cursor.
        assert_eq!(motion.cursor_row(Side::Right, 5, start), 5.0);
    }

    #[test]
    fn a_move_while_sliding_sets_off_from_where_it_has_got_to() {
        let mut motion = Motion::default();
        let start = Instant::now();
        motion.cursor_row(Side::Left, 0, start);
        motion.cursor_row(Side::Left, 10, start);
        let got_to = motion.cursor_row(Side::Left, 10, start + SLIDE / 3);
        let turned = motion.cursor_row(Side::Left, 0, start + SLIDE / 3);
        assert!((turned - got_to).abs() < 1e-9, "no jump: {got_to} then {turned}");
        assert!(motion.moving(start + SLIDE / 3));
    }

    #[test]
    fn a_new_directory_comes_up_a_row_at_a_time() {
        let mut motion = Motion::default();
        let start = Instant::now();
        let dir = Path::new("/somewhere");
        assert_eq!(motion.booted_rows(Side::Left, dir, 40, start), 1, "one row up to begin with");
        let later = motion.booted_rows(Side::Left, dir, 40, start + BOOT / 2);
        assert!(later > 1 && later < 40, "some way down: {later}");
        assert_eq!(motion.booted_rows(Side::Left, dir, 40, start + BOOT), 40, "all of it in the time a boot takes");
        // The same directory again - reread, a file added - stays up.
        assert_eq!(motion.booted_rows(Side::Left, dir, 41, start + BOOT * 2), 41);
        // A short one is not stretched to the full time.
        assert_eq!(motion.booted_rows(Side::Left, Path::new("/short"), 3, start), 1);
        assert_eq!(motion.booted_rows(Side::Left, Path::new("/short"), 3, start + BOOT_ROW * 3), 3);
    }

    #[test]
    fn a_new_directory_forgets_where_the_cursor_was() {
        let mut motion = Motion::default();
        let start = Instant::now();
        motion.booted_rows(Side::Left, Path::new("/a"), 1, start);
        motion.cursor_row(Side::Left, 9, start);
        motion.booted_rows(Side::Left, Path::new("/b"), 1, start);
        assert_eq!(motion.cursor_row(Side::Left, 0, start), 0.0, "no slide from a row of another directory");
    }

    #[test]
    fn a_popup_wipes_open_once_and_not_again_for_the_same_one() {
        let mut motion = Motion::default();
        let start = Instant::now();
        assert_eq!(motion.popup_open(None, start), None);
        assert_eq!(motion.popup_open(Some(PopupKind::Job), start), Some(0.0));
        assert_eq!(motion.popup_open(Some(PopupKind::Job), start + WIPE), Some(1.0));
        assert_eq!(motion.popup_open(Some(PopupKind::Job), start + WIPE * 3), Some(1.0), "drawn again, still open");
        assert_eq!(motion.popup_open(Some(PopupKind::Error), start + WIPE * 3), Some(0.0), "another opens afresh");
        motion.popup_open(None, start + WIPE * 4);
        assert_eq!(motion.popup_open(Some(PopupKind::Error), start + WIPE * 4), Some(0.0), "and the same, once closed");
    }

    #[test]
    fn a_flash_fades_to_nothing() {
        let start = Instant::now();
        let flash = Flash { paths: HashSet::new(), started: start };
        assert_eq!(flash.glow(start), Some(1.0));
        let mid = flash.glow(start + FLASH / 2).unwrap();
        assert!(mid > 0.0 && mid < 1.0);
        assert_eq!(flash.glow(start + FLASH), None);
    }

    #[test]
    fn frames_come_quickly_only_while_something_moves() {
        let mut app_state = AppState::new();
        app_state.options = Options::default();
        app_state.flash = Some(Flash { paths: HashSet::new(), started: Instant::now() });
        assert_eq!(app_state.frame_wait(), IDLE, "not with the option off");
        app_state.options.animation = true;
        assert_eq!(app_state.frame_wait(), FRAME);
        app_state.flash.as_mut().unwrap().started -= FLASH;
        assert_eq!(app_state.frame_wait(), IDLE);
        assert!(app_state.flash.is_none(), "let go of once over");
    }

    #[test]
    fn a_copy_flashes_what_it_made_and_the_trash_does_not() {
        let mut app_state = AppState::new();
        app_state.options = Options::default();
        let mark = Mark::of(&std::env::temp_dir(), false).expect("the temporary directory is there");
        let made = vec![Done::Copied { to: PathBuf::from("/x/a"), mark }, Done::Trashed { from: PathBuf::from("/x/b"), since: 0 }];
        app_state.flash_done(&made);
        assert!(app_state.flash.is_none(), "off, no flash");
        app_state.options.animation = true;
        app_state.flash_done(&made);
        let flash = app_state.flash.as_ref().expect("on, a flash");
        assert_eq!(flash.paths, HashSet::from([PathBuf::from("/x/a")]));
        app_state.flash = None;
        app_state.flash_done(&made[1..]);
        assert!(app_state.flash.is_none(), "nothing made, nothing to flash");
    }
}
