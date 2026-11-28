//! Find files (Alt+F7): a walk from a directory for names matching a pattern,
//! optionally containing text or a regex, of a size or modified time, on its
//! own thread so a large tree or slow disk blocks nothing.

use crate::find::Needle;
use crate::glob::Glob;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// What to look for, and where.
pub struct Query {
    pub start: PathBuf,
    /// Matched against each name as `+` matches: files, or directories with a
    /// trailing `/`.
    pub name: Glob,
    /// Text the file must contain. Directories contain none, so with this set
    /// only files are found.
    pub containing: Option<Text>,
    /// The file's required size. Directories have no size of their own, so with
    /// this set only files are found.
    pub size: Option<SizeRange>,
    /// When it was last modified, file or directory.
    pub modified: Option<TimeRange>,
    /// Hidden entries are skipped unless the panels show them, since the panel
    /// could not put its cursor on one.
    pub show_hidden: bool,
    /// Names are ordered as the panels order them: ignoring case, unless F11
    /// says otherwise.
    pub case_sensitive: bool,
}

/// Text to look for in a file.
pub enum Text {
    /// As typed, smart case as in Ctrl+F.
    Plain(Needle),
    /// A regular expression, smart case too.
    Regex(regex::bytes::Regex),
}

impl Text {
    /// What Containing holds, as text or a regular expression. None when empty;
    /// an error, in the regex's words, for an invalid expression.
    pub fn new(typed: &str, regex: bool) -> Result<Option<Self>, String> {
        if typed.is_empty() {
            return Ok(None);
        }
        if !regex {
            return Ok(Needle::new(typed).map(Text::Plain));
        }
        regex::bytes::RegexBuilder::new(typed)
            .case_insensitive(!crate::find::has_capital(typed, true))
            .multi_line(true)
            .size_limit(1 << 24)
            .build()
            .map(|regex| Some(Text::Regex(regex)))
            .map_err(|e| match e {
                regex::Error::Syntax(said) => t!("Not a regular expression: {why}", why = said.lines().last().unwrap_or(&said).trim_start_matches("error: ")),
                other => t!("Not a regular expression: {why}", why = other),
            })
    }
}

/// A file's allowed size range in bytes, both ends inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeRange {
    pub min: u64,
    pub max: u64,
}

impl SizeRange {
    /// `>10M`, `<1K`, `>=`, `<=`, or `1M..10M` (inclusive). Units K, M, G and T
    /// in powers of 1024, with or without B; a bare number is bytes; `1.5G`
    /// too. None when empty.
    pub fn parse(text: &str) -> Result<Option<Self>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let wrong = || t!("Size as >10M, <1K or 1M..10M, not {text}", text);
        let range = if let Some((from, to)) = text.split_once("..") {
            let (from, to) = (bytes(from).ok_or_else(wrong)?, bytes(to).ok_or_else(wrong)?);
            SizeRange { min: from.min(to), max: from.max(to) }
        } else if let Some(at) = text.strip_prefix(">=") {
            SizeRange {
                min: bytes(at).ok_or_else(wrong)?,
                max: u64::MAX,
            }
        } else if let Some(at) = text.strip_prefix("<=") {
            SizeRange { min: 0, max: bytes(at).ok_or_else(wrong)? }
        } else if let Some(at) = text.strip_prefix('>') {
            SizeRange {
                min: bytes(at).ok_or_else(wrong)?.saturating_add(1),
                max: u64::MAX,
            }
        } else if let Some(at) = text.strip_prefix('<') {
            let at = bytes(at).ok_or_else(wrong)?;
            if at == 0 {
                return Err(t!("Nothing is smaller than 0 bytes").to_string());
            }
            SizeRange { min: 0, max: at - 1 }
        } else {
            return Err(wrong());
        };
        Ok(Some(range))
    }

    fn holds(&self, size: u64) -> bool {
        (self.min..=self.max).contains(&size)
    }
}

/// `10M`, `1.5 GiB`, `200` as bytes.
fn bytes(text: &str) -> Option<u64> {
    let text = text.trim();
    let digits = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let (number, unit) = text.split_at(digits);
    let number: f64 = number.parse().ok()?;
    let unit = unit.trim().to_ascii_lowercase();
    let power = match unit.trim_end_matches('b').trim_end_matches('i') {
        "" => 0,
        "k" => 1,
        "m" => 2,
        "g" => 3,
        "t" => 4,
        _ => return None,
    };
    // "b" alone is bytes; "ib" alone is nothing.
    if unit == "ib" {
        return None;
    }
    let value = number * 1024f64.powi(power);
    (value.is_finite() && value < u64::MAX as f64).then_some(value.round() as u64)
}

/// A file's allowed modified range: from (inclusive) until (exclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeRange {
    pub after: Option<SystemTime>,
    pub before: Option<SystemTime>,
}

impl TimeRange {
    /// An age - `<7d` within seven days, `>1y` over a year ago, `1d..7d`
    /// between - in `min`, `h`, `d`, `w`, `mo` and `y`; or a date: `2026-10-01`
    /// that day, `>2026-10-01` after it, `<` before, `>=` and `<=` inclusive,
    /// and `2026-10-01..2026-10-31` from one to the other, both days whole.
    /// None when empty.
    pub fn parse(text: &str, now: chrono::DateTime<chrono::Local>) -> Result<Option<Self>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let wrong = || t!("Modified as <7d, >1y, 1d..7d, 2026-10-01 or >2026-10-01, not {text}", text);
        // A time too far back for the clock is rejected too.
        let at = |age: Duration| SystemTime::from(now).checked_sub(age).ok_or_else(wrong);
        let range = |after, before| Ok(Some(TimeRange { after, before }));
        // A day's start, and the next day's.
        let day = |text: &str| -> Option<(SystemTime, SystemTime)> {
            let date = chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()?;
            // Midnight, or where a clock change skips it (DST starting at
            // 00:00), the day's first minute.
            let start = |date: chrono::NaiveDate| {
                let midnight = date.and_hms_opt(0, 0, 0)?;
                (0..24 * 60).find_map(|minute| (midnight + chrono::TimeDelta::minutes(minute)).and_local_timezone(chrono::Local).earliest()).map(SystemTime::from)
            };
            Some((start(date)?, start(date.succ_opt()?)?))
        };
        if let Some((from, to)) = text.split_once("..") {
            if let (Some(from), Some(to)) = (day(from), day(to)) {
                let (first, last) = if from.0 <= to.0 { (from, to) } else { (to, from) };
                return range(Some(first.0), Some(last.1));
            }
            let (from, to) = (age(from).ok_or_else(wrong)?, age(to).ok_or_else(wrong)?);
            return range(Some(at(from.max(to))?), Some(at(from.min(to))?));
        }
        // Two-character operators first, or >= would read as > and "=1d".
        for operator in [">=", "<=", ">", "<"] {
            let Some(rest) = text.strip_prefix(operator) else {
                continue;
            };
            if let Some((start, end)) = day(rest) {
                return match operator {
                    ">" => range(Some(end), None),
                    ">=" => range(Some(start), None),
                    "<" => range(None, Some(start)),
                    _ => range(None, Some(end)),
                };
            }
            let age = age(rest).ok_or_else(wrong)?;
            // Under a week old is newer than a week ago.
            let at = at(age)?;
            return if operator.starts_with('<') { range(Some(at), None) } else { range(None, Some(at)) };
        }
        match day(text) {
            Some((start, end)) => range(Some(start), Some(end)),
            None => Err(wrong()),
        }
    }

    fn holds(&self, time: SystemTime) -> bool {
        self.after.is_none_or(|after| time >= after) && self.before.is_none_or(|before| time < before)
    }
}

/// `7d`, `12h`, `2 w`, `30min`, `6mo`, `1y` as a duration.
fn age(text: &str) -> Option<Duration> {
    let text = text.trim();
    let digits = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let (number, unit) = text.split_at(digits);
    let number: f64 = number.parse().ok()?;
    let seconds = match unit.trim().to_ascii_lowercase().as_str() {
        "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hour" | "hours" => 3600.0,
        "d" | "day" | "days" => 86400.0,
        "w" | "week" | "weeks" => 7.0 * 86400.0,
        "mo" | "month" | "months" => 30.0 * 86400.0,
        "y" | "year" | "years" => 365.0 * 86400.0,
        _ => return None,
    };
    Duration::try_from_secs_f64(number * seconds).ok()
}

/// The walk's progress reports.
pub enum Update {
    /// Searching this directory now. Sent only occasionally: a walk passes
    /// directories far faster than anyone could read them.
    Looking(PathBuf),
    /// A match, and whether it is a directory.
    Found(PathBuf, bool),
    /// Done: how many directories were unreadable, counted instead of stopping
    /// the walk, as du carries on past them.
    Finished { unreadable: usize },
}

/// Bytes read at a time when searching a file's contents, so a large file is
/// never held whole.
const CHUNK: usize = 64 * 1024;

/// Walk down from `query.start` in name order, reporting each match as found -
/// each directory's contents right after it, as `find` lists a tree. Links to
/// directories are not followed: one pointing up the tree would never end.
/// System trees are not entered unless the search started in one (see
/// is_system_tree). Stops when `cancel` is set, or `send` returns false because
/// nobody is listening.
pub fn search(query: &Query, cancel: &AtomicBool, send: &mut dyn FnMut(Update) -> bool) {
    let mut unreadable = 0;
    let mut reported = Instant::now();
    // The pending entries of each directory on the way down, deepest last. Kept
    // here instead of the call stack, so a tree thousands deep cannot overflow
    // it.
    let mut levels: Vec<std::vec::IntoIter<fs::DirEntry>> = Vec::new();
    let mut entering = Some(query.start.clone());
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if let Some(dir) = entering.take() {
            if reported.elapsed() >= crate::constants::SIZE_PROGRESS_INTERVAL {
                reported = Instant::now();
                if !send(Update::Looking(dir.clone())) {
                    return;
                }
            }
            match fs::read_dir(&dir) {
                Ok(entries) => {
                    let mut entries: Vec<fs::DirEntry> = entries.flatten().collect();
                    // Ordered as the panels order them, so a result is where
                    // the panel would put it - not bytewise, which put every
                    // capital first. The name itself breaks ties.
                    let case_sensitive = query.case_sensitive;
                    entries.sort_by_cached_key(|entry| {
                        let name = entry.file_name();
                        let shown = name.to_string_lossy().into_owned();
                        (if case_sensitive { shown } else { shown.to_lowercase() }, name)
                    });
                    levels.push(entries.into_iter());
                }
                Err(_) => unreadable += 1,
            }
        }
        let Some(level) = levels.last_mut() else {
            break;
        };
        let Some(entry) = level.next() else {
            levels.pop();
            continue;
        };

        let name = entry.file_name().to_string_lossy().into_owned();
        let hidden_by = if cfg!(windows) { entry.metadata().ok() } else { None };
        if !query.show_hidden && crate::fs_ops::is_hidden(&name, hidden_by.as_ref()) {
            continue;
        }
        // The entry itself: a link to a directory is a link here.
        let is_dir = entry.file_type().is_ok_and(|file_type| file_type.is_dir());
        let path = entry.path();
        let found = query.name.matches(&name, is_dir)
            && fits(query, &entry, &path, is_dir)
            && match &query.containing {
                None => true,
                Some(text) => !is_dir && holds(&path, text, cancel),
            };
        if found && !send(Update::Found(path.clone(), is_dir)) {
            return;
        }
        if is_dir && (!is_system_tree(&path) || is_system_tree(&query.start)) {
            entering = Some(path);
        }
    }
    send(Update::Finished { unreadable });
}

/// Whether an entry matches the requested size and time. For a link, its
/// target, as the panels show it; for a dangling one, the link itself. Only
/// looked up when requested, which a large walk would otherwise pay for at
/// every entry.
fn fits(query: &Query, entry: &fs::DirEntry, path: &Path, is_dir: bool) -> bool {
    if query.size.is_none() && query.modified.is_none() {
        return true;
    }
    if query.size.is_some() && is_dir {
        return false;
    }
    let Ok(metadata) = fs::metadata(path).or_else(|_| entry.metadata()) else {
        return false;
    };
    // A link to a directory has no size of its own either.
    if query.size.is_some() && metadata.is_dir() {
        return false;
    }
    query.size.is_none_or(|size| size.holds(metadata.len())) && query.modified.is_none_or(|modified| metadata.modified().is_ok_and(|time| modified.holds(time)))
}

/// Trees the system keeps for its machinery, not files: the kernel's process
/// and device views under /proc, /sys and /dev, and runtime state under /run
/// (credentials, portals, gvfs). Their entries pose as files: some never return
/// on read - a USB-C port's state under /sys was found blocking forever - and
/// the rest hold nothing a file search wants. /run/media, where removable media
/// mount, is the exception. The drive strip skips the same trees.
fn is_system_tree(path: &Path) -> bool {
    const MACHINERY: [&str; 4] = ["/proc", "/sys", "/dev", "/run"];
    MACHINERY.iter().any(|root| path.starts_with(root)) && !path.starts_with("/run/media")
}

/// Bytes of the last chunk a regex rescans with the next, for a match spanning
/// both. A longer match split between them is not found.
const REGEX_OVERLAP: usize = 4096;

/// Whether the file at `path` contains what `text` seeks. Read chunk by chunk,
/// each continuing from the last one's tail so a match split across two is
/// still found. Pipes and devices are never opened: one would block forever, or
/// never end. Anything unreadable contains nothing.
fn holds(path: &Path, text: &Text, cancel: &AtomicBool) -> bool {
    if !crate::fs_ops::is_regular_file(path) {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    // Enough of the last chunk kept for the longest match, however many bytes
    // its characters take.
    let overlap = match text {
        Text::Plain(needle) => needle.len() * 4,
        Text::Regex(_) => REGEX_OVERLAP,
    };
    let mut carried: Vec<u8> = Vec::new();
    let mut chunk = vec![0; CHUNK];
    // A match running to the end of the read, pending what comes next: `$` and
    // `\b` match at the end of the searched bytes, which is the file's end only
    // once nothing more can be read.
    let mut waiting = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let read = match file.read(&mut chunk) {
            Ok(0) => return waiting,
            Err(_) => return false,
            Ok(read) => read,
        };
        carried.extend_from_slice(&chunk[..read]);
        let found = match text {
            Text::Plain(needle) => {
                let text = String::from_utf8_lossy(&carried);
                needle.might_match(&text) && !needle.find_all(&text).is_empty()
            }
            Text::Regex(regex) => {
                waiting = false;
                regex.find_iter(&carried).any(|found| {
                    waiting = found.end() == carried.len();
                    !waiting
                })
            }
        };
        if found {
            return true;
        }
        let mut keep = carried.len().saturating_sub(overlap);
        // From a line start where one can be found, so ^ never matches
        // mid-line.
        if matches!(text, Text::Regex(_))
            && let Some(newline) = carried[keep..].iter().position(|&byte| byte == b'\n')
        {
            keep += newline + 1;
        }
        carried.drain(..keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(query: &Query) -> (Vec<String>, usize) {
        let mut found = Vec::new();
        let mut unreadable = None;
        search(query, &AtomicBool::new(false), &mut |update| {
            match update {
                Update::Found(path, is_dir) => {
                    let shown = path.strip_prefix(&query.start).unwrap().to_string_lossy().into_owned();
                    found.push(if is_dir { format!("{shown}/") } else { shown });
                }
                Update::Finished { unreadable: count } => unreadable = Some(count),
                Update::Looking(_) => {}
            }
            true
        });
        (found, unreadable.expect("the walk never said it was over"))
    }

    /// A small tree to search, under a name of the test's own: tests run in
    /// parallel, and one's pipe must not appear in another's results.
    fn tree(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fm84-search-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src").join("deep")).unwrap();
        fs::create_dir_all(dir.join(".hidden")).unwrap();
        fs::write(dir.join("Cargo.toml"), "[package]\nname = \"fm84\"\n").unwrap();
        fs::write(dir.join("src").join("main.rs"), "fn main() {\n    run();\n}\n").unwrap();
        fs::write(dir.join("src").join("deep").join("walk.rs"), "// Run it.\n").unwrap();
        fs::write(dir.join(".hidden").join("secret.rs"), "fn run() {}\n").unwrap();
        // A match spanning the boundary between two chunks.
        let mut big = vec![b'x'; CHUNK - 3];
        big.extend_from_slice(b"needle");
        fs::write(dir.join("src").join("big.txt"), big).unwrap();
        dir
    }

    fn query(dir: &Path, name: &str, containing: &str) -> Query {
        Query {
            start: dir.to_path_buf(),
            name: Glob::new(name).unwrap(),
            containing: Text::new(containing, false).unwrap(),
            size: None,
            modified: None,
            show_hidden: false,
            case_sensitive: false,
        }
    }

    #[test]
    fn names_are_found_in_tree_order_and_hidden_ones_left_out() {
        let dir = tree("names");
        let (found, unreadable) = run(&query(&dir, "*.rs", ""));
        assert_eq!(found, ["src/deep/walk.rs", "src/main.rs"]);
        assert_eq!(unreadable, 0);

        // Directories with a trailing /, and hidden ones when shown.
        let (found, _) = run(&Query { show_hidden: true, ..query(&dir, "*/", "") });
        assert_eq!(found, [".hidden/", "src/", "src/deep/"]);
        let (found, _) = run(&Query { show_hidden: true, ..query(&dir, "*.rs", "") });
        assert_eq!(found, [".hidden/secret.rs", "src/deep/walk.rs", "src/main.rs"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn text_is_found_in_any_case_unless_a_capital_says_otherwise() {
        let dir = tree("text");
        // "run" matches "run();" and "Run it.": lower case matches either case.
        assert_eq!(run(&query(&dir, "*", "run")).0, ["src/deep/walk.rs", "src/main.rs"]);
        assert_eq!(run(&query(&dir, "*", "Run")).0, ["src/deep/walk.rs"]);
        // Across a chunk boundary of a large file.
        assert_eq!(run(&query(&dir, "*", "needle")).0, ["src/big.txt"]);
        // With text to find, a directory is never found.
        assert!(run(&query(&dir, "*/", "fn")).0.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn what_cannot_be_read_is_counted_and_pipes_are_never_opened() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tree("unreadable");
        let pipe = std::ffi::CString::new(dir.join("pipe.rs").to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        fs::create_dir(dir.join("locked")).unwrap();
        fs::set_permissions(dir.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();

        // Would hang on the pipe, if opened.
        let (found, unreadable) = run(&query(&dir, "*", "fn"));
        assert_eq!(found, ["src/main.rs"]);
        // Root reads anything, so there is nothing to count.
        if fs::read_dir(dir.join("locked")).is_err() {
            assert_eq!(unreadable, 1);
        }
        fs::set_permissions(dir.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_systems_own_trees_are_left_out_unless_started_in() {
        for path in ["/proc", "/sys/class/net", "/dev/sda", "/run/user/1000/gvfs"] {
            assert!(is_system_tree(Path::new(path)), "{path}");
        }
        // By component, so names merely sharing a prefix are not matched.
        for path in ["/", "/home/sys", "/process", "/devices", "/run/media/me/stick", "/running"] {
            assert!(!is_system_tree(Path::new(path)), "{path}");
        }
        // Started inside one, it is searched: here /proc/self, where the walk
        // must descend into task/ to find a status file.
        #[cfg(target_os = "linux")]
        {
            let query = Query {
                start: "/proc/self".into(),
                name: Glob::new("status").unwrap(),
                containing: None,
                size: None,
                modified: None,
                show_hidden: true,
                case_sensitive: false,
            };
            let mut found = Vec::new();
            search(&query, &AtomicBool::new(false), &mut |update| {
                if let Update::Found(path, _) = update {
                    found.push(path);
                }
                true
            });
            assert!(found.contains(&PathBuf::from("/proc/self/status")));
            assert!(found.iter().any(|path| path.starts_with("/proc/self/task")), "{found:?}");
        }
    }

    #[test]
    fn results_come_in_the_order_the_panels_list_them() {
        let dir = std::env::temp_dir().join(format!("fm84-search-order-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for name in ["README", "app.rs", "Zed", "build.rs"] {
            fs::write(dir.join(name), "").unwrap();
        }
        // Both cases mixed, as the panels sort by default.
        assert_eq!(run(&query(&dir, "*", "")).0, ["app.rs", "build.rs", "README", "Zed"]);
        // And capitals first when F11 sorts case-sensitively.
        assert_eq!(run(&Query { case_sensitive: true, ..query(&dir, "*", "") }).0, ["README", "Zed", "app.rs", "build.rs"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_regular_expression_is_looked_for_smart_case() {
        let dir = tree("regex");
        let regex = |typed: &str| Query {
            containing: Text::new(typed, true).unwrap(),
            ..query(&dir, "*", "")
        };
        assert_eq!(run(&regex(r"fn \w+\(\)")).0, ["src/main.rs"]);
        // Lower case matches either case; \W is a class, not a capital.
        assert_eq!(run(&regex(r"^// run\W")).0, ["src/deep/walk.rs"]);
        assert!(run(&regex(r"^// RUN")).0.is_empty());
        // ^ is a line start, wherever the file was chunked.
        assert_eq!(run(&regex(r"^ +run\(")).0, ["src/main.rs"]);
        assert!(run(&regex(r"^needle")).0.is_empty());
        assert_eq!(run(&regex(r"x{3}needle$")).0, ["src/big.txt"]);
        // Nor is a chunk's end a line's or a word's end.
        let cut = dir.join("cut.txt");
        fs::write(&cut, format!("{}foobar\nend", "x".repeat(CHUNK - 3))).unwrap();
        let held = |typed: &str| holds(&cut, &Text::new(typed, true).unwrap().unwrap(), &AtomicBool::new(false));
        assert!(!held(r"foo$") && !held(r"foo\b"), "matched where the chunk was cut");
        assert!(held(r"foobar$") && held(r"^end$") && held(r"d\b"));
        // An invalid expression says why.
        let wrong = Text::new("fn (", true).err().unwrap();
        assert!(wrong.starts_with("Not a regular expression"), "{wrong}");
        assert!(Text::new("", true).unwrap().is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sizes_read_with_their_units_and_both_ends_included() {
        let parse = |text: &str| SizeRange::parse(text).unwrap().map(|range| (range.min, range.max));
        assert_eq!(parse(""), None);
        assert_eq!(parse(">10M"), Some((10 * 1024 * 1024 + 1, u64::MAX)));
        assert_eq!(parse(">= 10 MiB"), Some((10 * 1024 * 1024, u64::MAX)));
        assert_eq!(parse("<1k"), Some((0, 1023)));
        assert_eq!(parse("<=1KB"), Some((0, 1024)));
        assert_eq!(parse("1.5G..1M"), Some((1024 * 1024, 1536 * 1024 * 1024)));
        assert_eq!(parse(">200"), Some((201, u64::MAX)));
        for wrong in ["10M", ">ten", ">10Q", "<0", ">5iB"] {
            assert!(SizeRange::parse(wrong).is_err(), "{wrong}");
        }

        let dir = tree("size");
        // Directories have no size of their own, and are left out.
        let sized = |text: &str| Query {
            size: SizeRange::parse(text).unwrap(),
            ..query(&dir, "*", "")
        };
        assert_eq!(run(&sized(">60K")).0, ["src/big.txt"]);
        assert_eq!(run(&sized("<1K")).0, ["Cargo.toml", "src/deep/walk.rs", "src/main.rs"]);
        // Nor does a link to one, listed as its target.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("src"), dir.join("to-src")).unwrap();
            assert_eq!(run(&sized("<1M")).0, ["Cargo.toml", "src/big.txt", "src/deep/walk.rs", "src/main.rs"]);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn times_read_as_ages_or_as_days() {
        use chrono::TimeZone;
        let now = chrono::Local.with_ymd_and_hms(2026, 11, 5, 12, 0, 0).unwrap();
        let at = |y, m, d, h| SystemTime::from(chrono::Local.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap());
        let parse = |text: &str| TimeRange::parse(text, now).unwrap().unwrap();
        let week = Duration::from_secs(7 * 86400);
        assert_eq!(
            parse("<7d"),
            TimeRange {
                after: Some(SystemTime::from(now) - week),
                before: None
            }
        );
        assert_eq!(
            parse(">1w"),
            TimeRange {
                after: None,
                before: Some(SystemTime::from(now) - week)
            }
        );
        assert_eq!(
            parse("7d..1d"),
            TimeRange {
                after: Some(SystemTime::from(now) - week),
                before: Some(SystemTime::from(now) - Duration::from_secs(86400))
            }
        );
        // A day is whole.
        assert_eq!(
            parse("2026-10-01"),
            TimeRange {
                after: Some(at(2026, 10, 1, 0)),
                before: Some(at(2026, 10, 2, 0))
            }
        );
        assert_eq!(parse(">2026-10-01"), TimeRange { after: Some(at(2026, 10, 2, 0)), before: None });
        assert_eq!(parse(">=2026-10-01"), TimeRange { after: Some(at(2026, 10, 1, 0)), before: None });
        assert_eq!(parse("<2026-10-01"), TimeRange { after: None, before: Some(at(2026, 10, 1, 0)) });
        assert_eq!(parse("<=2026-10-01"), TimeRange { after: None, before: Some(at(2026, 10, 2, 0)) });
        assert_eq!(
            parse("2026-10-31..2026-10-01"),
            TimeRange {
                after: Some(at(2026, 10, 1, 0)),
                before: Some(at(2026, 11, 1, 0))
            }
        );
        assert!(parse("<2026-10-01").holds(at(2026, 9, 30, 23)) && !parse("<2026-10-01").holds(at(2026, 10, 1, 0)));
        assert_eq!(TimeRange::parse(" ", now).unwrap(), None);
        // An age alone says neither newer nor older.
        for wrong in ["7", "12h", "<7x", "2026-13-01", ">", "yesterday"] {
            assert!(TimeRange::parse(wrong, now).is_err(), "{wrong}");
        }
        // Nor one further back than the clock reaches.
        for wrong in [">300000000000y", "<300000000000y", "300000000000y..1d"] {
            assert!(TimeRange::parse(wrong, now).is_err(), "{wrong}");
        }

        let dir = tree("modified");
        let old = fs::File::options().write(true).open(dir.join("Cargo.toml")).unwrap();
        old.set_modified(SystemTime::now() - Duration::from_secs(30 * 86400)).unwrap();
        let aged = |text: &str| Query {
            modified: TimeRange::parse(text, chrono::Local::now()).unwrap(),
            ..query(&dir, "*", "")
        };
        assert_eq!(run(&aged(">7d")).0, ["Cargo.toml"]);
        assert!(!run(&aged("<7d")).0.contains(&"Cargo.toml".to_string()));
        // Directories have their own times, and are found by them.
        let dirs = Query { name: Glob::new("*/").unwrap(), ..aged("<7d") };
        assert!(run(&dirs).0.contains(&"src/".to_string()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_cancelled_walk_stops() {
        let dir = tree("cancel");
        let mut updates = 0;
        search(&query(&dir, "*", ""), &AtomicBool::new(true), &mut |_| {
            updates += 1;
            true
        });
        assert_eq!(updates, 0);
        fs::remove_dir_all(&dir).unwrap();
    }
    /// A day whose midnight a clock change skips - DST starting at 00:00, as in
    /// Brazil - is still a day, starting when it does. In its own child run,
    /// under a zone with such a day: the zone is process-wide, and other tests
    /// run alongside.
    #[test]
    fn a_day_without_a_midnight_starts_when_it_does() {
        const CHILD: &str = "FM84_TEST_SKIPPED_MIDNIGHT";
        if std::env::var_os(CHILD).is_none() {
            let module = module_path!().split_once("::").map_or("", |(_, module)| module);
            let name = format!("{module}::a_day_without_a_midnight_starts_when_it_does");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name, "--nocapture"])
                .env(CHILD, "1")
                // Three hours behind, two in summer, which starts at 00:00 on
                // November's first Sunday: 1 November 2026 starts at 01:00.
                .env("TZ", "BRT3BRST,M11.1.0/0,M2.3.0/0")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && said.contains("1 passed"), "the child run failed:\n{said}{}", String::from_utf8_lossy(&output.stderr));
            return;
        }
        use chrono::TimeZone;
        // The requested zone applies: that midnight does not exist.
        assert!(chrono::Local.with_ymd_and_hms(2026, 11, 1, 0, 30, 0).earliest().is_none(), "TZ not taken up");
        let first = SystemTime::from(chrono::Utc.with_ymd_and_hms(2026, 11, 1, 3, 0, 0).unwrap());
        let next = SystemTime::from(chrono::Utc.with_ymd_and_hms(2026, 11, 2, 2, 0, 0).unwrap());
        let now = chrono::Local::now();
        assert_eq!(TimeRange::parse("2026-11-01", now), Ok(Some(TimeRange { after: Some(first), before: Some(next) })));
        assert_eq!(TimeRange::parse(">=2026-11-01", now), Ok(Some(TimeRange { after: Some(first), before: None })));
        // The day before ends where this one starts.
        assert_eq!(TimeRange::parse("<=2026-10-31", now), Ok(Some(TimeRange { after: None, before: Some(first) })));
    }
}
