//! Paths as typed and compared: `~`, relative to a panel, completed, and
//! whether two name the same entry.

use super::*;

/// Climb from `path` to the nearest existing directory. A panel's directory can
/// be removed under it, along with several parents if a whole tree was deleted,
/// so this climbs until it finds something listable. None only if even the root
/// is unreachable.
pub fn nearest_existing_dir(path: &Path) -> Option<PathBuf> {
    let mut candidate = Some(path);
    while let Some(dir) = candidate {
        if dir.is_dir() {
            return Some(dir.to_path_buf());
        }
        candidate = dir.parent();
    }
    None
}

/// A path typed into a dialog. A leading `~` is home, as in a shell, and a
/// relative path is taken from `base`, the active panel's directory, so a bare
/// name copies beside the file.
pub fn typed_path(text: &str, base: &Path) -> PathBuf {
    // A non-UTF-8 `base` is shown only near enough: text that starts with
    // that, up to a separator, stands for `base` itself.
    if base.to_str().is_none() {
        let shown = base.to_string_lossy();
        if let Some(rest) = text.strip_prefix(shown.as_ref())
            && (rest.is_empty() || rest.starts_with(std::path::is_separator) || shown.ends_with(std::path::is_separator))
        {
            return base.join(rest.trim_start_matches(std::path::is_separator));
        }
    }
    let home = || env::home_dir().unwrap_or_default();
    let path = match text.strip_prefix('~') {
        Some("") => home(),
        Some(rest) if rest.starts_with(std::path::is_separator) => home().join(rest.trim_start_matches(std::path::is_separator)),
        _ => PathBuf::from(text),
    };
    base.join(path)
}

/// Resolve `.` and `..` textually, as a shell's `cd` does: `/a/b/../c` is
/// `/a/c` even when `b` is a link elsewhere. The panel shows the path it was
/// given, and one containing `..` would read as nonsense in the title and in
/// every path built from it.
pub fn tidy_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut tidy = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            // It removes the name before it. Right after the root there is
            // nothing above, so it is dropped; at the start of a relative path,
            // or after another `..`, it is kept, as it reaches further up than
            // the path says.
            Component::ParentDir => match tidy.components().next_back() {
                Some(Component::Normal(_)) => {
                    tidy.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => tidy.push(component),
            },
            _ => tidy.push(component),
        }
    }
    tidy
}

/// Tab in a typed path: complete the last name as far as all candidates agree,
/// adding a directory's separator once only one remains. None when there is
/// nothing to add. Hidden entries are offered only when shown, or when a dot
/// was typed. Smart case: lower case matches either case.
///
/// It reads the directory, so it can hang on a dead mount; the caller runs it
/// where that cannot freeze the screen.
pub fn complete_path(text: &str, base: &Path, show_hidden: bool) -> Option<String> {
    let split = text.rfind(std::path::is_separator).map_or(0, |index| index + 1);
    let (head, prefix) = text.split_at(split);
    let dir = if head.is_empty() { base.to_path_buf() } else { typed_path(head, base) };
    let fold = !prefix.chars().any(char::is_uppercase);
    let folded = |name: &str| -> Vec<char> { name.chars().map(|c| if fold { crate::find::fold_char(c) } else { c }).collect() };
    let wanted = folded(prefix);
    let hidden = show_hidden || prefix.starts_with('.');

    let mut candidates: Vec<(String, bool)> = read_dir(&dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let shown = hidden || !name.starts_with('.');
            // Following links, so one to a directory completes as a directory.
            (shown && folded(&name).starts_with(&wanted)).then(|| (name, entry.path().is_dir()))
        })
        .collect();
    candidates.sort();
    let (first, first_is_dir) = candidates.first()?.clone();

    let completed = if candidates.len() == 1 {
        if first_is_dir { format!("{first}{}", std::path::MAIN_SEPARATOR) } else { first }
    } else {
        // As far as all agree. The typed part keeps its case; the rest takes
        // the first candidate's.
        let first_chars: Vec<char> = first.chars().collect();
        let folded_first = folded(&first);
        let common = candidates[1..]
            .iter()
            .fold(first_chars.len(), |length, (name, _)| folded_first.iter().zip(folded(name)).take(length).take_while(|(a, b)| **a == *b).count());
        let typed = wanted.len();
        prefix.chars().chain(first_chars[typed.min(common)..common].iter().copied()).collect()
    };
    let result = format!("{head}{completed}");
    (result != text && completed.chars().count() >= prefix.chars().count()).then_some(result)
}

pub fn get_current_dir() -> Result<PathBuf, Error> {
    env::current_dir()
}

/// True for a regular file, following symlinks. Pipes, sockets and devices are
/// not, and should never be opened for reading: a named pipe waits for a writer
/// that may never come, and a device like /dev/zero reports size zero and never
/// ends.
pub fn is_regular_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

pub(super) fn not_regular(path: &Path) -> Error {
    Error::new(ErrorKind::InvalidInput, t!("Not a regular file: {path}", path = path.display()))
}

/// True for a name that stays in its directory: one plain component, not "." or
/// "..", without separators - "../x" or "sub/x" would rename or create
/// elsewhere.
pub fn is_plain_name(name: &str) -> bool {
    let mut components = Path::new(name).components();
    matches!(
        (components.next(), components.next()),
        (Some(std::path::Component::Normal(only)), None) if only == name
    )
}

/// True when two paths in the same directory are one entry: on a
/// case-insensitive filesystem "readme" and "README" are. Links are not
/// followed - a symlink to a file is its own entry, and renaming the file over
/// it would destroy it.
#[cfg(unix)]
pub fn is_same_entry(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (a.symlink_metadata(), b.symlink_metadata()) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// Windows has no stable file identity in std, but its directories are
/// case-insensitive, so names differing only in case are the same entry.
#[cfg(windows)]
pub fn is_same_entry(a: &Path, b: &Path) -> bool {
    let name = |path: &Path| path.file_name().map(|name| name.to_string_lossy().to_lowercase());
    a.parent() == b.parent() && name(a).is_some() && name(a) == name(b) && path_exists(a)
}

#[cfg(not(any(unix, windows)))]
pub fn is_same_entry(a: &Path, b: &Path) -> bool {
    a == b
}

/// An unused name beside `path`, for a copy kept beside a clash: `notes
/// (2).txt`, then `(3)`, as far as needed. An archive's double ending stays
/// whole (`src (2).tar.gz`, not `src.tar (2).gz`), and a name that is all
/// ending, like `.bashrc`, takes the number after it.
pub fn free_name(path: &Path) -> PathBuf {
    free_name_among(path, path_exists)
}

/// As `free_name`, skipping every name `taken` says is used.
pub fn free_name_among(path: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    // On the name's own bytes, so one that is not UTF-8 keeps them; the
    // endings looked for are ASCII, so it is split only beside ASCII.
    let name = path.file_name().unwrap_or_default().as_encoded_bytes();
    let double = [".tar.gz", ".tar.zst", ".tar.xz", ".tar.bz2"]
        .into_iter()
        .find(|ending| name.len() > ending.len() && name[name.len() - ending.len()..].eq_ignore_ascii_case(ending.as_bytes()));
    let split = match double {
        Some(ending) => name.len() - ending.len(),
        None => match name.iter().rposition(|&byte| byte == b'.') {
            Some(0) | None => name.len(),
            Some(dot) => dot,
        },
    };
    let (stem, ending) = name.split_at(split);
    (2u64..)
        .map(|number| {
            let mut numbered = stem.to_vec();
            numbered.extend_from_slice(format!(" ({number})").as_bytes());
            numbered.extend_from_slice(ending);
            // SAFETY: the bytes of an OsStr split beside an ASCII byte and
            // joined with ASCII text.
            path.with_file_name(unsafe { std::ffi::OsStr::from_encoded_bytes_unchecked(&numbered) })
        })
        .find(|candidate| !taken(candidate))
        .expect("some number is free")
}

/// True if anything occupies this path, including a dangling symlink, which
/// Path::exists() reports as absent because it follows the link.
pub fn path_exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn dots_are_worked_out_as_written() {
        let tidy = |path: &str| tidy_path(Path::new(path));
        assert_eq!(tidy("/a/b/../c"), Path::new("/a/c"));
        assert_eq!(tidy("/a/./b/"), Path::new("/a/b"));
        assert_eq!(tidy("/a/b/../.."), Path::new("/"));
        // Never above the root.
        assert_eq!(tidy("/../.."), Path::new("/"));
        assert_eq!(tidy("../x"), Path::new("../x"));
        assert_eq!(tidy("/a/../../b"), Path::new("/b"), "past the root, from below it");
        // A relative path keeps every step above its start.
        assert_eq!(tidy("../../x"), Path::new("../../x"));
        assert_eq!(tidy("a/../../x"), Path::new("../x"));
    }

    #[test]
    fn tab_fills_out_a_name_as_far_as_the_entries_agree() {
        let dir = std::env::temp_dir().join(format!("fm84-complete-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for sub in ["Documents", "downloads", "music", ".config"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        fs::write(dir.join("music.txt"), "").unwrap();
        let base = dir.display().to_string();
        let complete = |text: &str, hidden: bool| complete_path(text, &dir, hidden);
        let sep = std::path::MAIN_SEPARATOR;

        // One left: its whole name, plus a separator for a directory.
        assert_eq!(complete(&format!("{base}/Doc"), false), Some(format!("{base}/Documents{sep}")));
        // Smart case: lower case finds either, and the name comes as it is.
        assert_eq!(complete(&format!("{base}/doc"), false), Some(format!("{base}/Documents{sep}")));
        assert_eq!(complete(&format!("{base}/Dow"), false), None);
        // Several: as far as they agree, the typed part kept as typed.
        assert_eq!(complete(&format!("{base}/d"), false), Some(format!("{base}/do")));
        assert_eq!(complete(&format!("{base}/mu"), false), Some(format!("{base}/music")));
        // Nothing to add, and nothing matching.
        assert_eq!(complete(&format!("{base}/music"), false), None);
        assert_eq!(complete(&format!("{base}/x"), false), None);
        // From the panel's directory; hidden ones only when asked.
        assert_eq!(complete("Doc", false), Some(format!("Documents{sep}")));
        assert_eq!(complete("c", false), None);
        assert_eq!(complete("c", true), None);
        assert_eq!(complete(".c", false), Some(format!(".config{sep}")));
        assert_eq!(complete("", true).as_deref(), None);
        // Not a directory at all.
        assert_eq!(complete(&format!("{base}/nope/x"), false), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The branch, from anywhere in the repository; the commit when there is
    /// none; through a `.git` file, as worktrees have; and nothing outside one.
    #[test]
    fn the_git_branch_a_directory_is_on() {
        let dir = std::env::temp_dir().join(format!("fm84-git-branch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let repo = dir.join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("src").join("deep")).unwrap();
        fs::write(repo.join(".git").join("HEAD"), "ref: refs/heads/feature/tabs\n").unwrap();
        assert_eq!(git_branch(&repo).as_deref(), Some("feature/tabs"));
        assert_eq!(git_branch(&repo.join("src").join("deep")).as_deref(), Some("feature/tabs"));

        fs::write(repo.join(".git").join("HEAD"), "3d8eea0a1b2c3d4e5f60718293a4b5c6d7e8f901\n").unwrap();
        assert_eq!(git_branch(&repo).as_deref(), Some("3d8eea0"));

        let worktree = dir.join("worktree");
        let worktree_git = dir.join("gitdirs").join("worktree");
        fs::create_dir_all(&worktree).unwrap();
        fs::create_dir_all(&worktree_git).unwrap();
        fs::write(worktree.join(".git"), "gitdir: ../gitdirs/worktree\n").unwrap();
        fs::write(worktree_git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(git_branch(&worktree).as_deref(), Some("main"));

        let outside = dir.join("outside");
        fs::create_dir_all(&outside).unwrap();
        // Unless the temp directory is itself in a repository.
        assert_eq!(git_branch(&outside), git_branch(&std::env::temp_dir()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
