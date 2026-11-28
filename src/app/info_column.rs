//! The Info column: what the `columns` file's commands say of each entry - a
//! picture's size, a song's length, a PDF's pages. Run on a thread after
//! listing, like git marks, with values arriving as computed and cached until
//! the file changes.

use super::*;
use std::process::Stdio;

/// How long one command may take.
const TIMEOUT: Duration = Duration::from_secs(2);

/// The most entries a listing runs commands for: a directory of a hundred
/// thousand pictures is no place to start a hundred thousand programs.
const LIMIT: usize = 5000;

/// The longest value kept, in characters.
const LONGEST: usize = 40;

/// Cached values before the cache resets.
const CACHED: usize = 50_000;

/// A file's state when its command ran, and the command: if either changes, it
/// runs again.
type InfoKey = (PathBuf, u64, Option<SystemTime>, String);

/// One panel's values, and those pending.
#[derive(Default)]
pub struct PanelInfo {
    /// By the entry's name in the panel.
    pub values: HashMap<OsString, String>,
    /// The thread computing the rest, stopped when dropped.
    running: Option<(Receiver<InfoUpdate>, StopOnDrop)>,
}

enum InfoUpdate {
    Value(OsString, InfoKey, String),
    Done,
}

impl AppState {
    /// After a listing: cached values, and a thread for the rest - only with
    /// the column on, outside archives, and for files a `columns` line matches.
    pub(super) fn request_info(&mut self, side: Side, in_archive: bool) {
        let columns = if self.options.column_info && !in_archive { crate::options::load_columns() } else { Vec::new() };
        self.fill_info(side, &columns);
    }

    /// The values for `columns`, the `columns` file's lines.
    pub(super) fn fill_info(&mut self, side: Side, columns: &[crate::options::Association]) {
        self.panel_mut(side).info.running = None;
        let panel = self.panel(side);
        let mut values = HashMap::new();
        let mut todo = Vec::new();
        for item in panel.children.iter().filter(|item| !item.is_dir).take(LIMIT) {
            let path = item.path_in(&panel.dir);
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let Some(line) = columns.iter().find(|line| crate::opener::applies(line, &name)) else { continue };
            let key = (path.clone(), item.size_bytes, item.modified_at, line.command.clone());
            match self.info_cache.get(&key) {
                Some(value) => {
                    values.insert(item.name_os.clone(), value.clone());
                }
                None => todo.push((item.name_os.clone(), key)),
            }
        }
        self.panel_mut(side).info.values = values;
        if todo.is_empty() {
            return self.sort_by_info(side);
        }
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        std::thread::spawn(move || {
            for (name, key) in todo {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let value = run_command(&key.3, &key.0);
                if sender.send(InfoUpdate::Value(name, key, value)).is_err() {
                    return;
                }
            }
            let _ = sender.send(InfoUpdate::Done);
        });
        self.panel_mut(side).info.running = Some((receiver, StopOnDrop(stop)));
    }

    /// Take any values that came since the last frame. If sorting by them, the
    /// panel is resorted once all are in.
    pub fn poll_info(&mut self) {
        for side in Side::BOTH {
            let mut done = false;
            let mut came = Vec::new();
            if let Some((receiver, _)) = &self.panel(side).info.running {
                loop {
                    match receiver.try_recv() {
                        Ok(InfoUpdate::Value(name, key, value)) => came.push((name, key, value)),
                        Ok(InfoUpdate::Done) | Err(TryRecvError::Disconnected) => {
                            done = true;
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                    }
                }
            }
            if self.info_cache.len() + came.len() > CACHED {
                self.info_cache.clear();
            }
            for (name, key, value) in came {
                self.info_cache.insert(key, value.clone());
                self.panel_mut(side).info.values.insert(name, value);
            }
            if done {
                self.panel_mut(side).info.running = None;
                self.sort_by_info(side);
            }
        }
    }

    /// Sort the panel by its values when that is the chosen order: directories
    /// first if F11 says so, numbers in values compared as numbers, and entries
    /// without a value last. The listing is already sorted by name, and the
    /// stable sort keeps that among equals. The cursor stays on its entry.
    fn sort_by_info(&mut self, side: Side) {
        if self.options.sort_key != SortKey::Info {
            return;
        }
        let (dirs_first, descending) = (self.options.dirs_first, self.options.sort_descending);
        let panel = self.panel_mut(side);
        let cursor = panel.state.selected().and_then(|index| panel.children.get(index)).map(|item| item.name_os.clone());
        let start = usize::from(panel.children.first().is_some_and(Item::is_parent));
        let values = &panel.info.values;
        panel.children[start..].sort_by(|a, b| {
            use std::cmp::Ordering;
            if dirs_first && a.is_dir != b.is_dir {
                return if a.is_dir { Ordering::Less } else { Ordering::Greater };
            }
            match (values.get(&a.name_os), values.get(&b.name_os)) {
                (Some(a), Some(b)) if descending => natural(a, b).reverse(),
                (Some(a), Some(b)) => natural(a, b),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
        });
        if let Some(index) = cursor.and_then(|name| panel.children.iter().position(|item| item.name_os == name)) {
            panel.state.select(Some(index));
        }
    }

    /// E on F11's Info row: edit the `columns` file in F4's editor.
    pub fn edit_columns(&mut self) {
        self.dialog = None;
        let Some(file) = crate::options::columns_file() else {
            self.display_error(t!("No config directory to keep the commands in").to_string());
            return;
        };
        self.edit_config(file);
    }

    /// E on F11's Theme row: edit the `colors` file in F4's editor. Changes
    /// show within a second of saving.
    pub fn edit_colors(&mut self) {
        self.dialog = None;
        match crate::options::colors_file() {
            Some(file) => self.edit_config(file),
            None => self.display_error(t!("No config directory").to_string()),
        }
    }

    fn edit_config(&mut self, file: PathBuf) {
        if self.options.editor.trim().is_empty() {
            self.request_open(file, true);
        } else {
            self.external_edit = Some(file);
        }
    }
}

/// Two values in human order: numbers as numbers, so 800x600 comes before
/// 1920x1080 and 9:58 before 10:02, and the rest as case-insensitive text.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(&digit) = chars.peek().filter(|c| c.is_ascii_digit()) {
                        digits.push(digit);
                        chars.next();
                    }
                    digits.trim_start_matches('0').to_string()
                };
                let (x, y) = (number(&mut a), number(&mut b));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
                if order.is_ne() {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order.is_ne() {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The first non-empty line `command` prints for `path`, made safe to show.
/// Nothing if it fails to start or overruns its time - then it is stopped.
fn run_command(command: &str, path: &Path) -> String {
    use std::io::Read;
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let values = MenuValues {
        file: Some(path.to_path_buf()),
        files: vec![path.to_path_buf()],
        dir,
        other: PathBuf::new(),
    };
    let command = if uses_entries(command).0 { command.to_string() } else { format!("{command} {{file}}") };
    let mut process = shell_command(&command, &values);
    process.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    // Its own process group, so what the shell starts - a pipeline, a
    // background job - can be stopped with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut process, 0);
    let Ok(mut child) = process.spawn() else {
        return String::new();
    };
    // Read on its own thread, so a chatty command cannot fill the pipe and
    // stall; and abandoned if something it started holds the pipe open past its
    // end - which is then stopped, so the pipe closes and the thread ends
    // instead of waiting forever.
    let (sender, read) = mpsc::channel();
    if let Some(mut stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = (&mut stdout).take(64 * 1024).read_to_end(&mut out);
            let _ = sender.send(out);
        });
    }
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                stop_group(&child);
                let _ = child.kill();
                let _ = child.wait();
                return String::new();
            }
        }
    }
    let out = match read.recv_timeout(Duration::from_millis(200)) {
        Ok(out) => out,
        // Still held open: the rest is stopped, and earlier output arrives as
        // the pipe closes.
        Err(_) => {
            stop_group(&child);
            read.recv_timeout(Duration::from_millis(200)).unwrap_or_default()
        }
    };
    let text = String::from_utf8_lossy(&out);
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    line.chars().filter(|c| !c.is_control()).take(LONGEST).collect()
}

/// Kill what is left of `child`'s group. The group id stays taken while any
/// member lives, so it still names them after the shell exits.
#[cfg(unix)]
fn stop_group(child: &std::process::Child) {
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: kill only sends a signal; a vanished group gives ESRCH.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
}

#[cfg(not(unix))]
fn stop_group(_child: &std::process::Child) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_sort_with_their_numbers_as_numbers() {
        let mut values = vec!["1920x1080", "800x600", "10:02", "9:58", "Page", "page 2", "page 10", "007"];
        values.sort_by(|a, b| natural(a, b));
        assert_eq!(values, ["007", "9:58", "10:02", "800x600", "1920x1080", "Page", "page 2", "page 10"]);
    }

    /// Something a command leaves running with its output open is stopped once
    /// the value is in, not left holding the pipe and reader.
    #[cfg(unix)]
    #[test]
    fn what_a_command_leaves_running_is_stopped() {
        let dir = std::env::temp_dir().join(format!("fm84-info-left-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("file");
        std::fs::write(&file, "").unwrap();
        let mark = dir.join("mark");
        let command = format!("(sleep 1; touch '{}') & echo now {{file}}", mark.display());
        let value = run_command(&command, &file);
        assert!(value.starts_with("now"), "{value:?}");
        std::thread::sleep(Duration::from_millis(1500));
        assert!(!mark.exists(), "the background part was left running");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
