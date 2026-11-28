//! F11's night drive: after a few idle minutes, fm84 shows the Outrun grid;
//! the next key or mouse move brings the panels back, and does nothing else.

use super::*;

impl AppState {
    /// Start the drive after F11's idle minutes (never, for none), and only
    /// over
    /// the bare panels: not during a job, a question or an open file.
    pub fn poll_night_drive(&mut self) {
        let minutes = self.options.night_drive_minutes;
        if self.night_drive.is_none() && minutes > 0 && self.last_input.elapsed() >= Duration::from_secs(minutes * 60) && self.dialog.is_none() && !self.is_modal_open() {
            self.night_drive = Some(Instant::now());
        }
    }

    /// Input arrived. True when it only woke fm84 from the drive and should
    /// go
    /// no further.
    pub fn wake(&mut self) -> bool {
        self.last_input = Instant::now();
        // The POST screen works the same way.
        self.post.take().is_some() | self.night_drive.take().is_some()
    }
}
