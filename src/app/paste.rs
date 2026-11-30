//! Ctrl+V in a panel: what is on the clipboard, written as a new file in the
//! directory - a picture as itself, `pasted 2026-11-30 14-05-12.png`, text as
//! a `.txt`. Read and written on a thread of its own, as a hung clipboard
//! owner or a large picture would hold up the screen; Ctrl+Z takes it back.

use super::*;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The largest picture taken from the clipboard.
const IMAGE_MOST: usize = 64 * 1024 * 1024;

/// The longest text taken from the clipboard.
const TEXT_MOST: usize = 16 * 1024 * 1024;

/// A paste on its way: the directory it goes in, and the thread's answer.
pub struct Pasting {
    dir: PathBuf,
    receiver: Receiver<Result<PathBuf, Unpasted>>,
}

/// Why nothing was pasted.
#[derive(Debug)]
pub enum Unpasted {
    /// Neither a picture nor any text.
    Empty,
    /// The file could not be written.
    Failed(String),
}

/// The name a paste is saved under, by when it was made.
pub fn pasted_name(now: chrono::DateTime<chrono::Local>, ending: &str) -> String {
    format!("pasted {}.{ending}", now.format("%Y-%m-%d %H-%M-%S"))
}

/// Write the clipboard into `dir`: a picture if it holds one, else its text,
/// else `fallback` - fm84's own last copy, where the system's cannot be read,
/// as over SSH.
pub fn paste_into(dir: &Path, fallback: &str, now: chrono::DateTime<chrono::Local>) -> Result<PathBuf, Unpasted> {
    let (bytes, ending) = match crate::utils::read_clipboard_image(IMAGE_MOST) {
        Some(picture) => picture,
        None => {
            let text = crate::utils::read_system_clipboard(TEXT_MOST).filter(|text| !text.is_empty()).unwrap_or_else(|| fallback.to_string());
            if text.is_empty() {
                return Err(Unpasted::Empty);
            }
            (text.into_bytes(), "txt")
        }
    };
    crate::fs_ops::write_new(&dir.join(pasted_name(now, ending)), &bytes).map_err(|error| Unpasted::Failed(error.to_string()))
}

impl AppState {
    /// Ctrl+V: start pasting into the active panel's directory - or, in the
    /// tree, the one under its cursor. Not into an archive, the trash or a
    /// commit.
    pub fn paste_as_file(&mut self) {
        if self.pasting.is_some() {
            return;
        }
        let side = self.active_side;
        if self.refuse_in_archive(side) {
            return;
        }
        let dir = self.tree_cursor(side).unwrap_or_else(|| self.panel_dir(side));
        let fallback = self.clipboard.clone();
        let (sender, receiver) = channel();
        let into = dir.clone();
        std::thread::spawn(move || {
            let _ = sender.send(paste_into(&into, &fallback, chrono::Local::now()));
        });
        self.pasting = Some(Pasting { dir, receiver });
    }

    /// Each loop: the paste, once written - the panels showing its directory
    /// reread with the cursor on it, and a step for Ctrl+Z.
    pub fn poll_paste(&mut self) {
        let Some(pasting) = &self.pasting else {
            return;
        };
        let pasted = match pasting.receiver.try_recv() {
            Ok(pasted) => pasted,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(Unpasted::Empty),
        };
        let dir = pasting.dir.clone();
        self.pasting = None;
        match pasted {
            Ok(path) => {
                let name = path.file_name().unwrap_or_default().to_os_string();
                if let Some(mark) = Mark::of(&path, false) {
                    self.journal(UndoKind::Copy, vec![Done::Copied { to: path, mark }]);
                }
                for side in Side::BOTH {
                    if self.panel_dir(side) == dir {
                        self.reload_panel(side, (side == self.active_side).then_some(name.as_os_str()));
                    }
                }
                self.find_note = Some(t!("Pasted as {name}", name = name.to_string_lossy()));
            }
            Err(Unpasted::Empty) => self.find_note = Some(t!("Nothing to paste: the clipboard is empty").to_string()),
            Err(Unpasted::Failed(message)) => self.display_error(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::Options;
    use std::time::{Duration, Instant};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fm84-paste-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn noon() -> chrono::DateTime<chrono::Local> {
        use chrono::TimeZone;
        chrono::Local.with_ymd_and_hms(2026, 11, 30, 14, 5, 12).unwrap()
    }

    fn pasted(app_state: &mut AppState) {
        let started = Instant::now();
        while app_state.pasting.is_some() {
            assert!(started.elapsed() < Duration::from_secs(10), "the paste never came");
            std::thread::sleep(Duration::from_millis(5));
            app_state.poll_paste();
        }
    }

    #[test]
    fn a_paste_is_named_by_when_it_was_made() {
        assert_eq!(pasted_name(noon(), "png"), "pasted 2026-11-30 14-05-12.png");
    }

    /// The system clipboard is not read under test, so fm84's own copy is what
    /// lands: as a .txt, numbered beside one of the same name, and nothing at
    /// all from an empty clipboard.
    #[test]
    fn text_is_written_as_a_new_file_never_over_one() {
        let dir = scratch("text");
        let first = paste_into(&dir, "hello", noon()).unwrap();
        assert_eq!(first, dir.join("pasted 2026-11-30 14-05-12.txt"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "hello");
        let second = paste_into(&dir, "again", noon()).unwrap();
        assert_eq!(second, dir.join("pasted 2026-11-30 14-05-12 (2).txt"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "hello");
        assert!(matches!(paste_into(&dir, "", noon()), Err(Unpasted::Empty)));
        assert!(matches!(paste_into(&dir.join("gone"), "x", noon()), Err(Unpasted::Failed(_))));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Ctrl+V in a panel: the file appears with the cursor on it, the status
    /// bar says its name, and Ctrl+Z takes it away again.
    #[test]
    fn ctrl_v_pastes_into_the_panel_and_ctrl_z_takes_it_back() {
        let dir = scratch("panel");
        let mut app_state = AppState::new();
        app_state.options = Options::default();
        app_state.left.dir = dir.clone();
        app_state.active_side = Side::Left;
        app_state.reload_panel(Side::Left, None);
        app_state.clipboard = "note to self".to_string();

        app_state.paste_as_file();
        pasted(&mut app_state);
        let files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().path()).collect();
        let [file] = &files[..] else { panic!("{files:?}") };
        assert_eq!(std::fs::read_to_string(file).unwrap(), "note to self");
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("pasted ") && name.ends_with(".txt"), "{name}");
        assert_eq!(app_state.find_note, Some(format!("Pasted as {name}")));

        app_state.undo_last();
        let started = Instant::now();
        while app_state.workers.job.is_some() {
            assert!(started.elapsed() < Duration::from_secs(10), "the undo never ended");
            std::thread::sleep(Duration::from_millis(5));
            app_state.poll_transfer();
        }
        assert!(!file.exists());

        app_state.clipboard.clear();
        app_state.paste_as_file();
        pasted(&mut app_state);
        assert_eq!(app_state.find_note.as_deref(), Some("Nothing to paste: the clipboard is empty"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
