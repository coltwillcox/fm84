//! A click on a panel's git branch: the repository's branches, to switch.

use super::*;

/// The branches of the panel's repository, one highlighted.
pub struct BranchList {
    /// The directory of the panel it opened from, where git runs.
    pub dir: PathBuf,
    pub names: Vec<String>,
    /// The checked-out one, if any: none while HEAD is detached.
    pub current: Option<usize>,
    pub index: usize,
}

/// A switch git is still making after the UI stopped waiting.
pub struct PendingSwitch {
    pub branch: String,
    pub(super) answer: Receiver<Result<(), String>>,
}

impl AppState {
    /// Open the branch list on the checked-out one. Git runs on a thread with a
    /// time limit, as listings do: on a mount that stopped answering, the click
    /// says so instead of freezing the screen.
    pub fn open_branches(&mut self, side: Side) {
        if self.workers.branch_switch.is_some() {
            return;
        }
        // In an archive: the archive's repository.
        let dir = self.panel_real_dir(side);
        let (sender, answer) = mpsc::channel();
        let worker_dir = dir.clone();
        std::thread::spawn(move || {
            let _ = sender.send(crate::git::branches(&worker_dir));
        });
        match answer.recv_timeout(crate::constants::GIT_WAIT) {
            Ok(Ok((names, _))) if names.is_empty() => self.display_error(t!("No branches yet: nothing has been committed").to_string()),
            Ok(Ok((names, current))) => {
                self.dialog = Some(Dialog::Branches(Box::new(BranchList {
                    dir,
                    names,
                    current,
                    index: current.unwrap_or(0),
                })));
            }
            Ok(Err(e)) => self.display_error(e),
            Err(_) => self.display_error(t!("git did not answer").to_string()),
        }
    }

    /// Move the highlight by `step`, stopping at either end.
    pub fn move_branch_cursor(&mut self, step: isize) {
        if let Some(Dialog::Branches(list)) = &mut self.dialog {
            list.index = list.index.saturating_add_signed(step).min(list.names.len().saturating_sub(1));
        }
    }

    /// A click on a row: the first highlights it, a second on the highlighted
    /// row switches to it, as Enter does.
    pub fn click_branch(&mut self, column: u16, row: u16) {
        let Some(&(_, index)) = self.drawn.branch_rows.iter().find(|(cell, _)| cell.contains(Position::new(column, row))) else {
            return;
        };
        if let Some(Dialog::Branches(list)) = &mut self.dialog {
            if list.index == index {
                self.switch_branch();
            } else {
                list.index = index;
            }
        }
    }

    /// Enter: check out the highlighted branch and close the list; the current
    /// one just closes it. Waited for like the list, and if git takes longer,
    /// picked up when done.
    pub fn switch_branch(&mut self) {
        let Some(Dialog::Branches(list)) = self.dialog.take() else {
            return;
        };
        if Some(list.index) == list.current {
            return;
        }
        let Some(branch) = list.names.get(list.index).cloned() else {
            return;
        };
        let (sender, answer) = mpsc::channel();
        let (dir, worker_branch) = (list.dir, branch.clone());
        std::thread::spawn(move || {
            let _ = sender.send(crate::git::switch(&dir, &worker_branch));
        });
        match answer.recv_timeout(crate::constants::GIT_WAIT) {
            Ok(result) => self.finish_switch(result),
            Err(mpsc::RecvTimeoutError::Timeout) => self.workers.branch_switch = Some(PendingSwitch { branch, answer }),
            Err(mpsc::RecvTimeoutError::Disconnected) => self.finish_switch(Err(t!("Switching to {branch} stopped unexpectedly", branch))),
        }
    }

    /// Pick up a switch that outlasted the wait, once git is done.
    pub fn poll_branch_switch(&mut self) {
        let Some(pending) = &self.workers.branch_switch else {
            return;
        };
        let result = match pending.answer.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(t!("Switching to {branch} stopped unexpectedly", branch = pending.branch)),
        };
        self.workers.branch_switch = None;
        self.finish_switch(result);
    }

    /// A switch done or refused. Both panels are reread: either may be in the
    /// repository, and a switch changes its files as well as its branch.
    fn finish_switch(&mut self, result: Result<(), String>) {
        self.reload_panel(Side::Left, None);
        self.reload_panel(Side::Right, None);
        if let Err(e) = result {
            self.display_error(e);
        }
    }
}
