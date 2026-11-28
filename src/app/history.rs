//! Alt+Down: directories the panels have visited, across all tabs, to jump back
//! at once instead of step by step - and Alt+J, those visited in every run,
//! most used and most recent first.

use super::*;

/// The popup: every directory visited, newest first, narrowed to paths
/// containing each typed word.
pub struct HistoryList {
    pub input: TextInput,
    all: Vec<PathBuf>,
    /// What `input` lets through, in the same order.
    pub shown: Vec<PathBuf>,
    pub index: usize,
    /// Alt+J's list, narrowed as zoxide does, not Alt+Down's.
    pub jump: bool,
}

impl HistoryList {
    /// Narrow to paths containing every typed word, smart case as in Find: all
    /// lower case matches either case.
    fn narrow(&mut self) {
        let fold = !self.input.text.chars().any(char::is_uppercase);
        let folded = |text: &str| -> String { if fold { text.chars().map(crate::find::fold_char).collect() } else { text.to_string() } };
        if self.jump {
            let words: Vec<&str> = self.input.text.split_whitespace().collect();
            self.shown = self.all.iter().filter(|path| crate::options::jump_matches(path, &words)).cloned().collect();
            self.index = 0;
            return;
        }
        let words: Vec<String> = self.input.text.split_whitespace().map(folded).collect();
        self.shown = self.all.iter().filter(|path| words.iter().all(|word| folded(&path.to_string_lossy()).contains(word.as_str()))).cloned().collect();
        self.index = 0;
    }
}

impl AppState {
    /// Record that a panel went to `found` from `left`. Newest first, each
    /// directory once. `left` is kept too, after it, if missing - where the
    /// panels started, which nothing went to.
    pub(super) fn record_visit(&mut self, left: &Path, found: &Path) {
        self.visited.retain(|path| path != found);
        self.visited.insert(0, found.to_path_buf());
        if !self.visited.iter().any(|path| path == left) {
            self.visited.insert(1, left.to_path_buf());
        }
        self.visited.truncate(crate::constants::VISITED_MAX);
    }

    /// Alt+Down: the visited directories, opened on the newest that is not the
    /// active panel's.
    pub fn open_history(&mut self) {
        let here = self.panel_dir(self.active_side);
        let mut all = self.visited.clone();
        if all.is_empty() {
            all.push(here.clone());
        }
        let index = all.iter().position(|path| *path != here).unwrap_or(0);
        self.dialog = Some(Dialog::History(Box::new(HistoryList {
            input: TextInput::new(),
            shown: all.clone(),
            all,
            index,
            jump: false,
        })));
    }

    /// Alt+J: directories visited in this run and earlier ones, recently most
    /// used first - except the active panel's, which is no jump.
    pub fn open_jumps(&mut self) {
        let here = self.panel_dir(self.active_side);
        let all: Vec<PathBuf> = self.jumps.ranked(crate::options::now_seconds()).into_iter().filter(|path| *path != here).collect();
        self.dialog = Some(Dialog::History(Box::new(HistoryList {
            input: TextInput::new(),
            shown: all.clone(),
            all,
            index: 0,
            jump: true,
        })));
    }

    /// Move the highlight by `step`, stopping at either end.
    pub fn move_history_cursor(&mut self, step: isize) {
        if let Some(Dialog::History(list)) = &mut self.dialog {
            list.index = list.index.saturating_add_signed(step).min(list.shown.len().saturating_sub(1));
        }
    }

    /// The typed words the list is narrowed to.
    pub fn history_typed(&mut self) {
        if let Some(Dialog::History(list)) = &mut self.dialog {
            list.narrow();
        }
    }

    /// Enter: take the active panel to the highlighted one. If it is gone, say
    /// so, as Ctrl+L does, and stay.
    pub fn go_to_history(&mut self) {
        let Some(Dialog::History(list)) = self.dialog.take() else {
            return;
        };
        if let Some(path) = list.shown.into_iter().nth(list.index) {
            let side = self.active_side;
            self.request_listing(side, path, true, None, None, Travel::GoTo);
        }
    }
}
