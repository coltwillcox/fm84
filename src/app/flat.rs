//! Ctrl+B: every file under a panel's directory in one list, like Total
//! Commander's branch view - sorted by size, it shows what takes the space.

use super::*;

/// A panel listing more than one directory's entries, belonging to its
/// directory: under Ctrl+B every file below it, or results fed to it by Find
/// files.
#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    pub dir: PathBuf,
    /// Find files' results, by path from `dir`, and whether each is a
    /// directory. None for Ctrl+B's walk.
    pub feed: Option<Arc<Vec<(PathBuf, bool)>>>,
    /// The source, which decides key behaviour and drawing.
    pub kind: FeedKind,
}

/// What a fed panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FeedKind {
    /// Ctrl+B's walk, or Find files' or Alt+D's results.
    #[default]
    Found,
    /// The playing mixtape, shown by Alt+Shift+B, which Alt+B removes from.
    Basket,
    /// Alt+Shift+G's long-untouched files, drawn faded.
    Ghosts,
    /// Alt+Shift+I's files that are not what their names say, drawn masked.
    Impostors,
}

impl AppState {
    /// Rename Find files' results in either panel per `moves` - including what
    /// was inside a renamed directory. The list holds paths, and at the next
    /// reread a missing one counts as gone.
    pub fn feed_follow(&mut self, moves: &[(PathBuf, PathBuf)]) {
        // Mixtapes follow their files, including those inside a directory on a
        // tape - every tape, not just the playing one.
        let mut followed = false;
        for (path, _) in self.tapes.tapes.iter_mut().flat_map(|tape| &mut tape.items) {
            if let Some(moved) = moves.iter().find_map(|(from, to)| path.strip_prefix(from).ok().map(|below| if below.as_os_str().is_empty() { to.clone() } else { to.join(below) })) {
                *path = moved;
                followed = true;
            }
        }
        if followed {
            self.save_tapes();
        }
        for flat in [&mut self.left.flat, &mut self.right.flat].into_iter().flatten() {
            let Some(feed) = &flat.feed else { continue };
            let dir = &flat.dir;
            let followed: Vec<(PathBuf, bool)> = feed
                .iter()
                .map(|(relative, is_dir)| {
                    let at = dir.join(relative);
                    let moved = moves.iter().find_map(|(from, to)| at.strip_prefix(from).ok().map(|below| if below.as_os_str().is_empty() { to.clone() } else { to.join(below) }));
                    let relative = moved.and_then(|moved| moved.strip_prefix(dir).ok().map(Path::to_path_buf)).unwrap_or_else(|| relative.clone());
                    (relative, *is_dir)
                })
                .collect();
            flat.feed = Some(Arc::new(followed));
        }
    }

    pub fn flat(&self, side: Side) -> Option<&Flat> {
        self.panel(side).flat.as_ref()
    }

    /// Ctrl+B: list every file under the active panel's directory, or go back
    /// to the normal listing. It belongs to that directory, and the panel lists
    /// normally once it moves. Coming back, the cursor lands on what holds the
    /// file it was on.
    pub fn toggle_flat(&mut self) {
        let side = self.active_side;
        let panel = self.panel(side);
        let (children, state) = (&panel.children, &panel.state);
        let cursor = state.selected().and_then(|index| children.get(index)).map(|item| item.name_os.clone());
        let before = self.flat(side).cloned();
        let landing = match self.panel_mut(side).flat.take() {
            Some(_) => cursor.and_then(|name| Path::new(&name).components().next().map(|first| first.as_os_str().to_os_string())),
            None => {
                self.panel_mut(side).flat = Some(Flat {
                    dir: self.panel_dir(side),
                    feed: None,
                    kind: FeedKind::Found,
                });
                cursor
            }
        };
        self.reload_panel(side, landing.as_deref());
        // Still loading - a big tree - so Esc should leave it as it was.
        if let Some(pending) = &mut self.panel_mut(side).listing {
            pending.restore_flat = Some(before);
        }
    }
}
