//! Git's status for each panel entry: modified, staged, untracked, ignored or
//! conflicted. Asked on its own thread after listing, so a slow repository
//! never holds up the panel - marks arrive when git answers.

use super::*;

/// One panel's marks, and those pending.
#[derive(Default)]
pub struct PanelGit {
    /// The directory they are for.
    pub dir: PathBuf,
    pub status: Option<crate::git::Status>,
    /// The one git run for the panel, and its directory. Never more than one:
    /// in a large repository a status can take seconds, and a directory that
    /// keeps changing - a build writing into it - would start a new one every
    /// reread while older ones still ran.
    running: Option<(PathBuf, Receiver<Option<crate::git::Status>>)>,
    /// Asked again while one ran: once it finishes, one more run, however many
    /// rereads came meanwhile.
    queued: bool,
}

impl AppState {
    pub fn git_status(&self, side: Side) -> Option<&crate::git::Status> {
        self.panel(side).git.status.as_ref()
    }

    /// Ask git again about `dir`, just listed: in a repository, not in an
    /// archive, and only while F11 has marks on. The old marks stay until the
    /// new ones come, so a reread does not flicker; another directory's go at
    /// once.
    pub(super) fn request_git_marks(&mut self, side: Side, dir: &Path, in_repository: bool) {
        let wanted = in_repository && self.options.git_marks;
        let git = &mut self.panel_mut(side).git;
        if git.dir != dir {
            git.status = None;
            git.dir = dir.to_path_buf();
        }
        if !wanted {
            // Drop what is running: it would only bring marks back.
            git.status = None;
            git.running = None;
            git.queued = false;
            return;
        }
        if git.running.is_some() {
            git.queued = true;
        } else {
            git.start();
        }
    }

    /// Take any marks that came since the last frame, and start a queued run.
    pub fn poll_git_marks(&mut self) {
        for side in Side::BOTH {
            let git = &mut self.panel_mut(side).git;
            let Some((asked, answer)) = &git.running else {
                continue;
            };
            let status = match answer.try_recv() {
                Ok(status) => status,
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => None,
            };
            // About a directory the panel has since left: useless.
            if *asked == git.dir {
                git.status = status;
            }
            git.running = None;
            if std::mem::take(&mut git.queued) {
                git.start();
            }
        }
    }
}

impl PanelGit {
    /// Git, on its own thread, about the panel's directory.
    fn start(&mut self) {
        let (sender, answer) = mpsc::channel();
        let dir = self.dir.clone();
        std::thread::spawn(move || {
            let _ = sender.send(crate::git::status(&dir).ok());
        });
        self.running = Some((self.dir.clone(), answer));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rereads while git runs wait for it, and add up to one more run.
    #[test]
    fn one_git_at_a_time_and_one_more_for_what_came_meanwhile() {
        let dir = std::env::temp_dir().join(format!("fm84-git-throttle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let made = std::process::Command::new("git").arg("-C").arg(&dir).args(["init", "--quiet"]).output().is_ok_and(|output| output.status.success());
        if !made {
            return;
        }
        let mut app_state = AppState::new();
        let other = dir.join("other");
        for _ in 0..3 {
            app_state.request_git_marks(Side::Left, &dir, true);
        }
        assert!(app_state.left.git.running.is_some() && app_state.left.git.queued);
        // The queued run starts once the first is in, and nothing more.
        let wait = |app_state: &mut AppState| {
            let start = Instant::now();
            while app_state.left.git.running.is_some() && start.elapsed() < Duration::from_secs(10) {
                app_state.poll_git_marks();
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let start = Instant::now();
        while app_state.left.git.queued && start.elapsed() < Duration::from_secs(10) {
            app_state.poll_git_marks();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app_state.left.git.running.is_some(), "the one queued was not started");
        wait(&mut app_state);
        assert!(app_state.left.git.status.is_some() && !app_state.left.git.queued);

        // An answer about a directory the panel left is ignored.
        app_state.request_git_marks(Side::Left, &dir, true);
        std::fs::create_dir_all(&other).unwrap();
        app_state.request_git_marks(Side::Left, &other, true);
        assert!(app_state.left.git.status.is_none());
        let start = Instant::now();
        while app_state.left.git.queued && start.elapsed() < Duration::from_secs(10) {
            app_state.poll_git_marks();
            assert!(app_state.left.git.status.is_none(), "marks for the directory left behind");
            std::thread::sleep(Duration::from_millis(5));
        }
        wait(&mut app_state);
        assert!(app_state.left.git.status.is_some() && app_state.left.git.dir == other);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
