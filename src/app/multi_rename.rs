//! F2 with a selection: rename every chosen entry by a pattern - `[N]` the
//! name, `[E]` the extension, `[C]` a counter - then find and replace and a
//! case change, with old and new names side by side before anything happens.
//! A `/` in the new name sorts the entry into folders below its directory -
//! `[Exif:year]/[Exif:month]/[N].[E]` - made as needed.

use super::*;

/// The case change applied to each new name, last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaseChange {
    Unchanged,
    Lower,
    Upper,
    /// The first letter capital, the rest lower case.
    First,
    /// Each word's first letter capital, the rest lower case.
    Title,
}

impl CaseChange {
    const ALL: [CaseChange; 5] = [CaseChange::Unchanged, CaseChange::Lower, CaseChange::Upper, CaseChange::First, CaseChange::Title];

    pub fn label(self) -> &'static str {
        match self {
            CaseChange::Unchanged => t!("Unchanged"),
            CaseChange::Lower => t!("lower case"),
            CaseChange::Upper => t!("UPPER CASE"),
            CaseChange::First => t!("First letter"),
            CaseChange::Title => t!("Title Case"),
        }
    }

    fn apply(self, name: &str) -> String {
        match self {
            CaseChange::Unchanged => name.to_string(),
            CaseChange::Lower => name.to_lowercase(),
            CaseChange::Upper => name.to_uppercase(),
            CaseChange::First => {
                let mut chars = name.chars();
                chars.next().map(|first| first.to_uppercase().chain(chars.as_str().to_lowercase().chars()).collect()).unwrap_or_default()
            }
            CaseChange::Title => {
                let mut out = String::new();
                let mut start = true;
                for c in name.chars() {
                    if start {
                        out.extend(c.to_uppercase());
                    } else {
                        out.extend(c.to_lowercase());
                    }
                    start = !c.is_alphanumeric() && c != '\'';
                }
                out
            }
        }
    }
}

/// One entry being renamed.
pub struct RenameEntry {
    /// Its current path.
    pub path: PathBuf,
    /// Its name as shown, and as the pattern reads it.
    pub old: String,
    /// False for a non-UTF-8 name, which `old` only approximates: a name made
    /// from it would lose the unreadable bytes.
    pub readable: bool,
    /// The file's metadata, read when a pattern first asks - and cached, as the
    /// table is rebuilt on every key.
    pub meta: std::cell::OnceCell<crate::metadata::Fields>,
}

/// Why a new name is not possible.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RenameProblem {
    /// Empty, `.` or `..`, or containing a separator.
    NotPlain,
    /// Two new names are the same.
    Twice,
    /// Something else in the directory already has it.
    Taken,
    /// The old name is not valid UTF-8, so no new one can be made from it.
    Unreadable,
    /// The pattern asks for metadata the file lacks - a picture without EXIF, a
    /// song without tags.
    NoMetadata,
}

impl RenameProblem {
    pub fn label(self) -> &'static str {
        match self {
            RenameProblem::NotPlain => t!("not a plain name"),
            RenameProblem::Twice => t!("given twice"),
            RenameProblem::Taken => t!("already exists"),
            RenameProblem::Unreadable => t!("name not readable as text"),
            RenameProblem::NoMetadata => t!("not in the file"),
        }
    }
}

/// The dialog, as filled in.
pub struct MultiRename {
    pub entries: Vec<RenameEntry>,
    /// The pattern, the search text, and its replacement.
    pub fields: [TextInput; 3],
    /// The focused field; one past them is the case row.
    pub focus: usize,
    pub case: CaseChange,
    /// The table's first shown row, and how many it last showed.
    pub scroll: usize,
    pub room: usize,
}

/// The dialog row that changes case instead of being typed into.
pub const CASE_ROW: usize = 3;

impl MultiRename {
    pub fn new(entries: Vec<RenameEntry>) -> Self {
        let mut pattern = TextInput::new();
        pattern.set("[N].[E]".to_string());
        MultiRename {
            entries,
            fields: [pattern, TextInput::new(), TextInput::new()],
            focus: 0,
            case: CaseChange::Unchanged,
            scroll: 0,
            room: 1,
        }
    }

    /// Each entry's new name, and what blocks it, if anything.
    pub fn preview(&self) -> Vec<(String, Option<RenameProblem>)> {
        // Each new name, and whether the pattern asked for missing metadata.
        let (names, missing): (Vec<String>, Vec<bool>) = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let missing = std::cell::Cell::new(false);
                let lookup = |key: &str| {
                    let value = entry.meta.get_or_init(|| crate::metadata::read(&entry.path)).get(key).cloned();
                    missing.set(missing.get() || value.is_none());
                    value
                };
                let name = new_name_with(&entry.old, index, &self.fields[0].text, &self.fields[1].text, &self.fields[2].text, self.case, &lookup);
                (name, missing.get())
            })
            .unzip();
        let changing: Vec<bool> = self.entries.iter().zip(&names).map(|(entry, name)| *name != entry.old).collect();
        // An unchanged entry stays at its own path - not one rebuilt from its
        // name as text, which for a non-UTF-8 name is different.
        let targets: Vec<PathBuf> = self
            .entries
            .iter()
            .zip(&names)
            .zip(&changing)
            .map(|((entry, name), &changing)| if changing { target_of(&entry.path, name) } else { entry.path.clone() })
            .collect();
        // What moves away frees its name for another - compared as the
        // filesystem compares names, like the rest.
        let leaving: HashSet<OsString> = self.entries.iter().zip(&changing).filter(|(_, changing)| **changing).map(|(entry, _)| fold_for_fs(&entry.path)).collect();
        let mut seen: HashMap<OsString, usize> = HashMap::new();
        for target in &targets {
            *seen.entry(fold_for_fs(target)).or_default() += 1;
        }
        // The folders the new names go into, below each entry's own
        // directory: one that is also a new name, or a file already there,
        // is in the way - not a link to a directory, which is gone into.
        let folders: Vec<Vec<PathBuf>> = self.entries.iter().zip(&targets).map(|(entry, target)| new_folders(&entry.path, target)).collect();
        let all_folders: HashSet<OsString> = folders.iter().flatten().map(|folder| fold_for_fs(folder)).collect();
        self.entries
            .iter()
            .zip(names)
            .zip(targets.iter().zip(changing))
            .zip(missing)
            .zip(&folders)
            .map(|((((entry, name), (target, changing)), lacking), folders)| {
                let problem = if !changing {
                    // Unchanged, it only blocks another.
                    (seen[&fold_for_fs(target)] > 1).then_some(RenameProblem::Twice)
                } else if !entry.readable {
                    Some(RenameProblem::Unreadable)
                } else if lacking {
                    Some(RenameProblem::NoMetadata)
                } else if !is_plain_relative(&name) {
                    Some(RenameProblem::NotPlain)
                } else if seen[&fold_for_fs(target)] > 1 || all_folders.contains(&fold_for_fs(target)) {
                    Some(RenameProblem::Twice)
                } else if folders.iter().any(|folder| path_exists(folder) && !folder.is_dir()) || (!leaving.contains(&fold_for_fs(target)) && path_exists(target) && !crate::fs_ops::is_same_entry(&entry.path, target)) {
                    Some(RenameProblem::Taken)
                } else {
                    None
                };
                (name, problem)
            })
            .collect()
    }
}

/// A path as the filesystem compares names: case-insensitively on Windows and
/// macOS.
pub(super) fn fold_for_fs(path: &Path) -> OsString {
    // There names are text. Elsewhere they are bytes, compared as such, so two
    // that only read alike as text stay distinct.
    if cfg!(any(windows, target_os = "macos")) {
        path.to_string_lossy().to_lowercase().into()
    } else {
        path.as_os_str().to_os_string()
    }
}

/// What divides a new name into folders: `/`, and on Windows `\` too, its
/// own separator. Elsewhere `\` is a character a name may hold.
const FOLDER_SEPARATORS: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };

/// Where `path` goes under its new `name`: beside itself, or - the name
/// holding a separator - into folders below its directory.
pub fn target_of(path: &Path, name: &str) -> PathBuf {
    let mut target = path.parent().map(Path::to_path_buf).unwrap_or_default();
    target.extend(name.split(FOLDER_SEPARATORS));
    target
}

/// A new name that stays where it should: one plain name, or plain names
/// joined by separators into folders below the entry's directory - none
/// empty, `.` or `..`.
pub fn is_plain_relative(name: &str) -> bool {
    name.split(FOLDER_SEPARATORS).all(crate::fs_ops::is_plain_name)
}

/// The folders between `path`'s directory and `target`, outermost first:
/// none for a name beside it.
fn new_folders(path: &Path, target: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    target
        .ancestors()
        .skip(1)
        .take_while(|folder| *folder != dir && folder.starts_with(dir))
        .map(Path::to_path_buf)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// Make the folders `moves` go into that are not there yet. Returns those
/// made, outermost first, for Ctrl+Z to take away again; the error comes with
/// them, so what was made is still known.
fn make_folders(moves: &[(PathBuf, PathBuf)]) -> Result<Vec<PathBuf>, (Vec<PathBuf>, std::io::Error)> {
    let mut made: Vec<PathBuf> = Vec::new();
    for (from, to) in moves {
        for folder in new_folders(from, to) {
            if folder.symlink_metadata().is_ok() {
                continue;
            }
            match std::fs::create_dir(&folder) {
                Ok(()) => made.push(folder),
                Err(error) => return Err((made, error)),
            }
        }
    }
    Ok(made)
}

/// `old`'s name and extension: the extension follows the last dot, with none
/// for a name whose only dot leads, like `.bashrc`. A name ending in a dot,
/// like `file.`, has an empty extension - which is not none: the dot is part of
/// the name, and `[N].[E]` keeps it.
pub fn split_name(old: &str) -> (&str, Option<&str>) {
    match old.rsplit_once('.') {
        Some((name, extension)) if !name.is_empty() => (name, Some(extension)),
        _ => (old, None),
    }
}

/// The new name for `old`, the `index`th chosen. In `pattern`:
///
/// - `[N]` the name without extension, `[E]` the extension, either with a
///   letter range: `[N2-5]`, `[N3-]` from the third on, `[N4]` the fourth
///   alone. `.[E]` with no extension leaves no dot.
/// - `[C]` a counter from 1, or `[C10]` from 10, `[C10+5]` in fives, and
///   `[C:3]` or `[C10+5:3]` zero-padded to at least three digits.
/// - `[Exif:date]`, `[Tag:artist]`, `[Pdf:title]` and the rest of
///   metadata::KNOWN: the file's metadata, as `metadata` gives it.
///
/// Anything else in brackets is kept as written. Then every `find` is replaced,
/// and finally the case changed.
#[cfg(test)]
pub fn new_name(old: &str, index: usize, pattern: &str, find: &str, replace: &str, case: CaseChange) -> String {
    new_name_with(old, index, pattern, find, replace, case, &|_| None)
}

/// new_name, with the file's metadata available.
pub fn new_name_with(old: &str, index: usize, pattern: &str, find: &str, replace: &str, case: CaseChange, metadata: &dyn Fn(&str) -> Option<String>) -> String {
    let (name, extension) = split_name(old);
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        // A literal bracket just before a token, as in `[[N]]`, is kept as
        // written, and the token after it read.
        if let Some(inner) = after[..close].rfind('[') {
            out.push_str(&rest[open..=open + inner]);
            rest = &after[inner..];
            continue;
        }
        let token = &after[..close];
        match expand(token, name, extension.unwrap_or_default(), index, metadata) {
            Some(text) => {
                if extension.is_none() && token == "E" && out.ends_with('.') {
                    out.pop();
                }
                out.push_str(&text);
            }
            None => {
                out.push('[');
                out.push_str(token);
                out.push(']');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    if !find.is_empty() {
        out = out.replace(find, replace);
    }
    case.apply(&out)
}

/// What a bracketed token stands for; None for a non-token.
fn expand(token: &str, name: &str, extension: &str, index: usize, metadata: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if token.contains(':') && !token.starts_with('C') {
        let key = crate::metadata::KNOWN.iter().find(|key| key.eq_ignore_ascii_case(token))?;
        return Some(metadata(key).map(|value| fit_for_name(&value)).unwrap_or_default());
    }
    let mut chars = token.chars();
    let kind = chars.next()?;
    let spec = chars.as_str();
    match kind {
        'N' => letters(name, spec),
        'E' => letters(extension, spec),
        'C' => counter(spec, index),
        _ => None,
    }
}

/// A value made name-safe: what no filesystem allows in a name (separators,
/// Windows' reserved signs, control characters) turned into dashes.
fn fit_for_name(value: &str) -> String {
    let fit: String = value.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    fit.trim().trim_end_matches('.').to_string()
}

/// `text`, or the letters a range picks: `2-5`, `3-`, `4`. Counted from 1, cut
/// short at the text's end.
fn letters(text: &str, range: &str) -> Option<String> {
    if range.is_empty() {
        return Some(text.to_string());
    }
    let number = |part: &str| part.parse::<usize>().ok().filter(|&number| number > 0);
    let (from, to) = match range.split_once('-') {
        Some((from, "")) => (number(from)?, usize::MAX),
        Some((from, to)) => (number(from)?, number(to)?),
        None => {
            let at = number(range)?;
            (at, at)
        }
    };
    Some(text.chars().skip(from - 1).take(to.saturating_sub(from - 1)).collect())
}

/// The longest name most filesystems allow, in bytes.
const MAX_NAME: usize = 255;

/// The counter for the `index`th entry: `[C]`, `[C10]`, `[C10+5]`, any of them
/// with `:3` for at least three digits.
fn counter(spec: &str, index: usize) -> Option<String> {
    let (numbers, width) = match spec.split_once(':') {
        // No wider than a name can be: every keystroke and frame builds one per
        // entry, and [C:1000000000] would be gigabytes.
        Some((numbers, width)) => (numbers, width.parse::<usize>().ok().filter(|&width| width <= MAX_NAME)?),
        None => (spec, 0),
    };
    let (start, step): (u64, u64) = match numbers.split_once('+') {
        Some((start, step)) => (if start.is_empty() { 1 } else { start.parse().ok()? }, step.parse().ok()?),
        None => (if numbers.is_empty() { 1 } else { numbers.parse::<u64>().ok()? }, 1),
    };
    let value = start.saturating_add(step.saturating_mul(index as u64));
    Some(format!("{value:0width$}"))
}

impl AppState {
    /// F2 with a selection: the dialog, on the selection.
    pub fn open_multi_rename(&mut self, items: Vec<PathBuf>) {
        let entries = items
            .into_iter()
            .filter_map(|path| {
                let name = path.file_name()?;
                Some(RenameEntry {
                    old: name.to_string_lossy().into_owned(),
                    readable: name.to_str().is_some(),
                    path,
                    meta: Default::default(),
                })
            })
            .collect::<Vec<_>>();
        if !entries.is_empty() {
            self.dialog = Some(Dialog::MultiRename(Box::new(MultiRename::new(entries))));
        }
    }

    /// Tab/Shift+Tab or Down/Up: the next or previous field, the case row
    /// included.
    pub fn multi_rename_switch_field(&mut self, forward: bool) {
        if let Some(Dialog::MultiRename(rename)) = &mut self.dialog {
            let count = CASE_ROW + 1;
            rename.focus = if forward { (rename.focus + 1) % count } else { (rename.focus + count - 1) % count };
        }
    }

    /// Left/Right or Space on the case row.
    pub fn multi_rename_case(&mut self, forward: bool) {
        if let Some(Dialog::MultiRename(rename)) = &mut self.dialog {
            let all = CaseChange::ALL;
            let at = all.iter().position(|&case| case == rename.case).unwrap_or(0);
            rename.case = all[if forward { (at + 1) % all.len() } else { (at + all.len() - 1) % all.len() }];
        }
    }

    /// Page Up and Page Down through the table.
    pub fn multi_rename_scroll(&mut self, step: isize) {
        if let Some(Dialog::MultiRename(rename)) = &mut self.dialog {
            let last = rename.entries.len().saturating_sub(rename.room);
            rename.scroll = rename.scroll.saturating_add_signed(step).min(last);
        }
    }

    /// Enter: rename everything, unless any name is impossible, which keeps the
    /// dialog open on the table showing why. Names moving to where another is
    /// leaving - `a` to `b` while `b` goes to `c`, or swaps - go through a
    /// scratch name first, so none is overwritten on the way.
    pub fn apply_multi_rename(&mut self) {
        let Some(Dialog::MultiRename(rename)) = &self.dialog else {
            return;
        };
        let preview = rename.preview();
        if let Some(problem) = preview.iter().find_map(|(_, problem)| *problem) {
            let count = preview.iter().filter(|(_, problem)| problem.is_some()).count();
            self.display_error(tn!(
                count,
                "{count} of the new names cannot be had: {why} - see the table",
                "{count} of the new names cannot be had: {why} - see the table",
                count,
                why = problem.label()
            ));
            return;
        }
        let Some(Dialog::MultiRename(rename)) = self.dialog.take() else {
            return;
        };
        let moves: Vec<(PathBuf, PathBuf)> = rename
            .entries
            .iter()
            .zip(&preview)
            .filter(|(entry, (name, _))| *name != entry.old)
            .map(|(entry, (name, _))| (entry.path.clone(), target_of(&entry.path, name)))
            .collect();
        let (made, result) = match make_folders(&moves) {
            Ok(made) => (made, rename_all(&moves)),
            Err((made, error)) => (made, Err((0, error))),
        };

        let renamed = match &result {
            Ok(()) => moves.len(),
            Err((done, _)) => *done,
        };
        // Nothing moved in: the folders made for it go again at once.
        let made = if renamed == 0 {
            made.iter().rev().for_each(|folder| drop(std::fs::remove_dir(folder)));
            Vec::new()
        } else {
            made
        };
        self.journal_renames_into(&moves[..renamed], made);
        for (from, to) in moves.iter().take(renamed) {
            if let Some(size) = self.dir_sizes.remove(from) {
                self.dir_sizes.insert(to.clone(), size);
            }
        }
        self.feed_follow(&moves[..renamed]);
        // The cursor stays on its entry, under the new name.
        let side = self.active_side;
        let panel = self.panel(side);
        let (children, state, dir) = (&panel.children, &panel.state, &panel.dir);
        let landing = state.selected().and_then(|index| children.get(index)).map(|item| {
            let at = item.path_in(dir);
            let now = moves.iter().take(renamed).find(|(from, _)| *from == at).map(|(_, to)| to.clone()).unwrap_or(at);
            // Sorted into a folder, the cursor goes to the folder.
            now.strip_prefix(dir).ok().and_then(|relative| relative.iter().next()).map(std::ffi::OsStr::to_os_string).unwrap_or_else(|| item.name_os.clone())
        });
        if result.is_ok() {
            self.clear_active_selections();
        }
        self.reload_panel(side, landing.as_deref());
        if let Err((done, e)) = result {
            self.display_error(t!("Renamed {done} of {total}, then: {e}", done, total = moves.len(), e));
        }
    }
}

impl AppState {
    /// Journal the renames done, for Ctrl+Z.
    pub(crate) fn journal_renames(&mut self, moves: &[(PathBuf, PathBuf)]) {
        self.journal_renames_into(moves, Vec::new());
    }

    /// Journal the renames done, and the folders made for them - taken away
    /// on Ctrl+Z if empty by then.
    fn journal_renames_into(&mut self, moves: &[(PathBuf, PathBuf)], made: Vec<PathBuf>) {
        let mut steps: Vec<Done> = moves
            .iter()
            .filter_map(|(from, to)| {
                let mark = Mark::of(to, false)?;
                Some(Done::Moved { from: from.clone(), to: to.clone(), mark })
            })
            .collect();
        self.scores.files_renamed += steps.len() as u64;
        self.scores.save();
        steps.extend(made.into_iter().map(|path| Done::MadeDir { path }));
        self.journal(UndoKind::Rename, steps);
    }
}

/// Rename all of `moves`, through scratch names when one goes where another is
/// leaving. The error comes with how many were done.
pub(super) fn rename_all(moves: &[(PathBuf, PathBuf)]) -> Result<(), (usize, std::io::Error)> {
    // On a case-insensitive filesystem, `b` blocks `a` going to `B` until it
    // has moved itself.
    let sources: HashSet<OsString> = moves.iter().map(|(from, _)| fold_for_fs(from)).collect();
    let chained = moves.iter().any(|(from, to)| to != from && sources.contains(&fold_for_fs(to)));
    if chained { rename_through_scratch(moves) } else { rename_each(moves) }
}

/// Rename `from` to `to`, refusing if something is already there. The preview
/// found nothing, but it compares names the usual way, and a drive may not: a
/// FAT stick on Linux treats `ax` and `Ax` as one name, and a rename would
/// overwrite whichever came first.
fn rename_unless_taken(from: &Path, to: &Path) -> std::io::Result<()> {
    if path_exists(to) && !crate::fs_ops::is_same_entry(from, to) {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, t!("{path} already exists", path = to.display())));
    }
    crate::fs_ops::rename_path(from.to_path_buf(), to.to_path_buf())
}

/// Each straight to its new name, stopping at the first failure. The error
/// comes with how many were done.
fn rename_each(moves: &[(PathBuf, PathBuf)]) -> Result<(), (usize, std::io::Error)> {
    for (done, (from, to)) in moves.iter().enumerate() {
        rename_unless_taken(from, to).map_err(|e| (done, e))?;
    }
    Ok(())
}

/// Each to an unused name first, then all on to their new ones. A failure on
/// the way out restores those already moved. A failure on the way in restores
/// the rest only where their old names are still free - rename would overwrite
/// whatever moved in - leaving others under their scratch names, to be noticed
/// and fixed.
fn rename_through_scratch(moves: &[(PathBuf, PathBuf)]) -> Result<(), (usize, std::io::Error)> {
    let mut parked: Vec<(PathBuf, &PathBuf, &PathBuf)> = Vec::new();
    for (index, (from, to)) in moves.iter().enumerate() {
        let mut scratch = from.with_file_name(format!(".fm84-rename-{}-{index}", std::process::id()));
        let mut tries = 0;
        while path_exists(&scratch) {
            tries += 1;
            scratch = from.with_file_name(format!(".fm84-rename-{}-{index}-{tries}", std::process::id()));
        }
        if let Err(e) = crate::fs_ops::rename_path(from.clone(), scratch.clone()) {
            for (scratch, from, _) in parked.iter().rev() {
                let _ = crate::fs_ops::rename_path(scratch.clone(), (*from).clone());
            }
            return Err((0, e));
        }
        parked.push((scratch, from, to));
    }
    for (done, (scratch, _, to)) in parked.iter().enumerate() {
        if let Err(e) = rename_unless_taken(scratch, to) {
            for (scratch, from, _) in &parked[done..] {
                if !path_exists(from) {
                    let _ = crate::fs_ops::rename_path(scratch.clone(), (*from).clone());
                }
            }
            return Err((done, e));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/` makes folders everywhere; `\` only on Windows, where it is the
    /// separator - elsewhere it is part of the name.
    /// A photograph's year and month, each a token, sort it into dated
    /// folders.
    #[test]
    fn a_photograph_sorts_into_its_year_and_month() {
        let metadata = |key: &str| match key {
            "exif:year" => Some("2026".to_string()),
            "exif:month" => Some("03".to_string()),
            _ => None,
        };
        let name = new_name_with("IMG_1.jpg", 0, "[Exif:year]/[Exif:month]/[N].[E]", "", "", CaseChange::Unchanged, &metadata);
        assert_eq!(name, "2026/03/IMG_1.jpg");
    }

    #[test]
    fn a_separator_in_a_new_name_makes_folders() {
        let file = Path::new("dir").join("photo.jpg");
        assert_eq!(target_of(&file, "2026/03/photo.jpg"), Path::new("dir").join("2026").join("03").join("photo.jpg"));
        assert!(is_plain_relative("2026/03/photo.jpg"));
        assert!(!is_plain_relative("2026//photo.jpg") && !is_plain_relative("../photo.jpg") && !is_plain_relative("a/"));
        if cfg!(windows) {
            assert_eq!(target_of(&file, "2026\\03\\photo.jpg"), Path::new("dir").join("2026").join("03").join("photo.jpg"));
            assert!(is_plain_relative("2026\\03/photo.jpg"));
            assert!(!is_plain_relative("2026\\\\photo.jpg") && !is_plain_relative("..\\photo.jpg"));
        } else {
            assert_eq!(target_of(&file, "a\\b.jpg"), Path::new("dir").join("a\\b.jpg"));
            assert!(is_plain_relative("a\\b.jpg"));
        }
    }

    fn named(old: &str, index: usize, pattern: &str) -> String {
        new_name(old, index, pattern, "", "", CaseChange::Unchanged)
    }

    #[test]
    fn patterns_take_the_name_the_extension_and_a_counter() {
        assert_eq!(named("photo.JPG", 0, "[N].[E]"), "photo.JPG");
        assert_eq!(named("archive.tar.gz", 0, "[N]-old.[E]"), "archive.tar-old.gz");
        // No extension, and no dot left for it.
        assert_eq!(named("Makefile", 0, "[N].[E]"), "Makefile");
        assert_eq!(named(".bashrc", 0, "[N].[E]"), ".bashrc");
        // An empty extension keeps its dot.
        assert_eq!(named("file.", 0, "[N].[E]"), "file.");
        assert_eq!(named("file.", 0, "[N]_old.[E]"), "file_old.");
        assert_eq!(named("x.txt", 0, "[E]_[N]"), "txt_x");
        // Letters by position, from 1, cut short at the end.
        assert_eq!(named("abcdefg.txt", 0, "[N2-4]"), "bcd");
        assert_eq!(named("abcdefg.txt", 0, "[N5-]"), "efg");
        assert_eq!(named("abcdefg.txt", 0, "[N3]"), "c");
        assert_eq!(named("ab.txt", 0, "[N2-9]"), "b");
        assert_eq!(named("žvaka.txt", 0, "[N1-2]"), "žv");
        // Counters.
        assert_eq!(named("a.txt", 0, "[C].[E]"), "1.txt");
        assert_eq!(named("a.txt", 2, "[C].[E]"), "3.txt");
        assert_eq!(named("a.txt", 2, "[C10+5]"), "20");
        assert_eq!(named("a.txt", 4, "[C:3]_[N]"), "005_a");
        assert_eq!(named("a.txt", 1, "[C0+2:2]"), "02");
        // Wider than a name can be is not a counter.
        assert_eq!(named("a.txt", 0, "[C:255]").len(), 255);
        assert_eq!(named("a.txt", 0, "[C:256]"), "[C:256]");
        assert_eq!(named("a.txt", 0, "[C:99999999999]"), "[C:99999999999]");
        // A non-token is kept as written.
        assert_eq!(named("a.txt", 0, "[N] [x] [N0] [C+] [unclosed"), "a [x] [N0] [C+] [unclosed");
        // A literal bracket around a token.
        assert_eq!(named("a.txt", 2, "[[C]] [N]"), "[3] a");
        assert_eq!(named("a.txt", 0, "[x[N]]"), "[xa]");
    }

    /// The file's metadata fills its token, made name-safe; a token for missing
    /// metadata is left as written.
    #[test]
    fn metadata_tokens_fill_from_the_file() {
        let lookup = |key: &str| match key {
            "exif:date" => Some("2026-03-14 18.02.11".to_string()),
            "tag:artist" => Some("AC/DC: Live?".to_string()),
            _ => None,
        };
        let named = |pattern: &str| new_name_with("IMG_0001.JPG", 0, pattern, "", "", CaseChange::Unchanged, &lookup);
        assert_eq!(named("[Exif:date].[E]"), "2026-03-14 18.02.11.JPG");
        assert_eq!(named("[tag:ARTIST] - [N]"), "AC-DC- Live- - IMG_0001");
        assert_eq!(named("[Exif:lens]"), "[Exif:lens]");
        assert_eq!(named("[Pdf:title]x"), "x");
    }

    /// A file lacking the metadata the pattern asks for is refused, not renamed
    /// to what is left - `.jpg`, for a picture without EXIF.
    #[test]
    fn a_file_without_the_metadata_asked_for_is_refused() {
        let dir = std::env::temp_dir().join(format!("fm84-rename-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plain.jpg"), "not a photograph").unwrap();
        let entry = RenameEntry {
            path: dir.join("plain.jpg"),
            old: "plain.jpg".into(),
            readable: true,
            meta: Default::default(),
        };
        let mut rename = MultiRename::new(vec![entry]);
        rename.fields[0].set("[Exif:date].[E]".to_string());
        assert_eq!(rename.preview()[0].1, Some(RenameProblem::NoMetadata));
        rename.fields[0].set("[N]-1.[E]".to_string());
        assert_eq!(rename.preview()[0], ("plain-1.jpg".to_string(), None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn find_replace_and_case_come_after_the_pattern() {
        assert_eq!(new_name("my_holiday_photo.JPG", 0, "[N].[E]", "_", " ", CaseChange::Title), "My Holiday Photo.Jpg");
        assert_eq!(new_name("Report.TXT", 0, "[N].[E]", "", "x", CaseChange::Lower), "report.txt");
        assert_eq!(new_name("report.txt", 0, "[N].[E]", "rep", "", CaseChange::Upper), "ORT.TXT");
        assert_eq!(new_name("hELLO wORLD.md", 0, "[N]", "", "", CaseChange::First), "Hello world");
        assert_eq!(new_name("it's done", 0, "[N]", "", "", CaseChange::Title), "It's Done");
    }
    /// A rename never overwrites what is at its new name: where the preview
    /// could not see a clash - on a case-insensitive drive, or names differing
    /// only in how accents are composed - the second is refused, and the first
    /// stays.
    #[test]
    fn a_rename_never_writes_over_another() {
        let dir = std::env::temp_dir().join(format!("fm84-rename-no-clobber-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        type Renamer = fn(&[(PathBuf, PathBuf)]) -> Result<(), (usize, std::io::Error)>;
        for (how, rename) in [("each", rename_each as Renamer), ("through scratch", rename_through_scratch as Renamer)] {
            for name in ["one", "two"] {
                std::fs::write(dir.join(name), name).unwrap();
            }
            let moves = [(dir.join("one"), dir.join("same")), (dir.join("two"), dir.join("same"))];
            let result = rename(&moves);
            assert!(matches!(result, Err((1, ref e)) if e.kind() == std::io::ErrorKind::AlreadyExists), "{how}: {result:?}");
            assert_eq!(std::fs::read_to_string(dir.join("same")).unwrap(), "one", "{how}");
            assert_eq!(std::fs::read_to_string(dir.join("two")).unwrap(), "two", "{how}: put back");
            std::fs::remove_file(dir.join("same")).unwrap();
            std::fs::remove_file(dir.join("two")).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// Two non-UTF-8 names that read alike as text are still different names:
    /// left unchanged, they block nobody, and the rest can still be renamed.
    #[cfg(unix)]
    #[test]
    fn names_alike_only_as_text_do_not_clash() {
        use std::os::unix::ffi::OsStrExt;
        let dir = Path::new("/nowhere");
        let unreadable = |bytes: &[u8]| {
            let name = std::ffi::OsStr::from_bytes(bytes);
            RenameEntry {
                path: dir.join(name),
                old: name.to_string_lossy().into_owned(),
                readable: false,
                meta: Default::default(),
            }
        };
        let entries = vec![
            unreadable(b"a\xff"),
            unreadable(b"a\xfe"),
            RenameEntry {
                path: dir.join("b.txt"),
                old: "b.txt".into(),
                readable: true,
                meta: Default::default(),
            },
        ];
        let mut rename = MultiRename::new(entries);
        rename.fields[1].set("b".to_string());
        rename.fields[2].set("c".to_string());
        let preview = rename.preview();
        assert_eq!(preview[2].0, "c.txt");
        assert!(preview.iter().all(|(_, problem)| problem.is_none()), "{:?}", preview.iter().map(|(_, problem)| *problem).collect::<Vec<_>>());
    }
}
