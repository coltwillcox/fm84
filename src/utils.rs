use crate::constants::*;
use ratatui::style::Color;
use std::ffi::{OsStr, OsString};
use std::io::{Write, stdout};
use std::path::Path;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Width in terminal columns, as the layout needs. Not the byte length, nor the
/// character count: CJK characters take two columns.
pub fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// A byte count as the panels show it, rounded to whole KiB, MiB and so on (kB,
/// MB when F11 picks powers of 1000).
pub fn format_size(bytes: u64) -> String {
    let (step, units) = if crate::display::decimal_sizes() { (1000.0, DECIMAL_UNITS) } else { (1024.0, UNITS) };
    let mut size = bytes as f64;
    let mut unit_index = 0;

    // Rounded before comparing: 1023.6 KiB rounds to a whole number, which is
    // the next unit up - not "1024 KiB".
    while size.round() >= step && unit_index < units.len() - 1 {
        size /= step;
        unit_index += 1;
    }

    format!("{:.0} {}", size, units[unit_index])
}

/// A local time, or None for one beyond the calendar: before year 1 or after
/// 9999. A file can carry one - tmpfs keeps any second - and the date library
/// would panic on it, ending fm84, with nothing useful to show anyway.
pub fn local_time(time: std::time::SystemTime) -> Option<chrono::DateTime<chrono::Local>> {
    // From 0001-01-01 to the end of 9999, in seconds from 1970.
    const RANGE: std::ops::RangeInclusive<i64> = -62_135_596_800..=253_402_300_799;
    let (seconds, nanoseconds) = match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(since) => (i64::try_from(since.as_secs()).ok()?, since.subsec_nanos()),
        Err(before) => {
            let before = before.duration();
            let seconds = i64::try_from(before.as_secs()).ok()?;
            if before.subsec_nanos() == 0 { (-seconds, 0) } else { (-seconds - 1, 1_000_000_000 - before.subsec_nanos()) }
        }
    };
    if !RANGE.contains(&seconds) {
        return None;
    }
    chrono::DateTime::from_timestamp(seconds, nanoseconds).map(|utc| utc.with_timezone(&chrono::Local))
}

/// A modified time as the Modified column shows it. `now` is passed in so
/// relative dates are testable, and so one frame measures every row from the
/// same moment.
pub fn format_modified(time: std::time::SystemTime, format: crate::options::DateFormat, now: std::time::SystemTime) -> String {
    use crate::options::DateFormat;
    match format {
        // A time beyond the calendar is unknown.
        DateFormat::Short => local_time(time).map_or_else(|| "?".to_string(), |local| local.format("%d/%m/%y %H:%M").to_string()),
        DateFormat::Iso => local_time(time).map_or_else(|| "?".to_string(), |local| local.format("%Y-%m-%d %H:%M").to_string()),
        DateFormat::Relative => {
            // A future time - a file from a machine with a fast clock - reads
            // as just now instead of a negative age.
            let seconds = now.duration_since(time).map_or(0, |age| age.as_secs());
            match seconds {
                0..60 => t!("just now").to_string(),
                60..3600 => t!("{count} min ago", count = seconds / 60),
                3600..86_400 => t!("{count} h ago", count = seconds / 3600),
                86_400..2_592_000 => {
                    let count = seconds / 86_400;
                    tn!(count, "{count} day ago", "{count} days ago", count)
                }
                2_592_000..31_536_000 => t!("{count} mo ago", count = seconds / 2_592_000),
                _ => t!("{count} yr ago", count = seconds / 31_536_000),
            }
        }
    }
}

/// A time to the second, for the detail lines, with day, month and year in
/// F11's date order. Relative has no exact form, and the column already gives
/// the age; the detail gives the time itself, as the short form does.
pub fn format_exact(time: std::time::SystemTime, format: crate::options::DateFormat) -> String {
    use crate::options::DateFormat;
    let Some(local) = local_time(time) else {
        return "?".to_string();
    };
    match format {
        DateFormat::Short | DateFormat::Relative => local.format("%d/%m/%y %H:%M:%S").to_string(),
        DateFormat::Iso => local.format("%Y-%m-%d %H:%M:%S").to_string(),
    }
}

/// A byte count with thousands separators, so a long figure reads at a glance.
pub fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

/// The system clipboard as text, read via whichever desktop clipboard tool
/// exists - OSC 52 only writes, as most terminals do not let programs read the
/// clipboard. None if no tool exists or answers in time, or the clipboard is
/// not text or exceeds `most` bytes: over SSH, say, or with a picture copied.
pub fn read_system_clipboard(most: usize) -> Option<String> {
    // Not from a test, which would read whatever its runner last copied.
    if cfg!(test) {
        return None;
    }
    let present = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    paste_commands(present("WAYLAND_DISPLAY"), present("DISPLAY")).into_iter().find_map(|command| run_paste(command, most, std::time::Duration::from_secs(2)))
}

/// The programs printing the system clipboard as text, likeliest first: the
/// system's own on macOS and Windows; on Wayland its own, then X11's for
/// desktops running both.
pub fn paste_commands(wayland: bool, x11: bool) -> Vec<&'static [&'static str]> {
    let mut commands: Vec<&'static [&'static str]> = Vec::new();
    if cfg!(target_os = "macos") {
        commands.push(&["pbpaste"]);
    }
    if cfg!(windows) {
        commands.push(&["powershell", "-NoProfile", "-NonInteractive", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard -Raw"]);
    }
    if wayland {
        commands.push(&["wl-paste", "--no-newline", "--type", "text"]);
    }
    if x11 {
        commands.push(&["xclip", "-selection", "clipboard", "-out", "-target", "UTF8_STRING"]);
        commands.push(&["xsel", "--clipboard", "--output"]);
    }
    commands
}

/// `command`'s output as text, when it exits within `wait` having printed at
/// most `most` bytes of UTF-8. Still running by then, it is killed: a hung
/// clipboard owner would otherwise block this.
pub fn run_paste(command: &[&str], most: usize, wait: std::time::Duration) -> Option<String> {
    let text = String::from_utf8(run_paste_bytes(command, most, wait)?).ok()?;
    // PowerShell ends its output with its own line end.
    Some(if cfg!(windows) { text.strip_suffix("\r\n").map(str::to_string).unwrap_or(text) } else { text })
}

/// As `run_paste`, the output as the bytes it is.
pub fn run_paste_bytes(command: &[&str], most: usize, wait: std::time::Duration) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let (program, args) = command.split_first()?;
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let stdout = child.stdout.take()?;
    // Read as it comes, so a long clipboard cannot fill the pipe and deadlock
    // us with the program.
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.take(most as u64 + 1).read_to_end(&mut bytes);
        bytes
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let bytes = reader.join().ok()?;
                return (status.success() && bytes.len() <= most).then_some(bytes);
            }
            Ok(None) if started.elapsed() < wait => std::thread::sleep(std::time::Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// A picture on the system clipboard - a screenshot, an image copied in a
/// browser - as its file's bytes and their ending, `png` most often. None if
/// it holds none, it exceeds `most` bytes, or no tool reads it: on Wayland
/// wl-paste, on X11 xclip, on macOS osascript.
pub fn read_clipboard_image(most: usize) -> Option<(Vec<u8>, &'static str)> {
    // Not from a test, which would read whatever its runner last copied.
    if cfg!(test) {
        return None;
    }
    let wait = std::time::Duration::from_secs(5);
    let present = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let mut bytes = None;
    if cfg!(target_os = "macos") {
        let said = run_paste_bytes(&["osascript", "-e", "the clipboard as «class PNGf»"], most * 2 + 64, wait);
        bytes = said.and_then(|said| applescript_data(&said));
    }
    if bytes.is_none() && present("WAYLAND_DISPLAY") {
        let types = run_paste(&["wl-paste", "--list-types"], 64 * 1024, wait);
        bytes = types.as_deref().and_then(image_type).and_then(|kind| run_paste_bytes(&["wl-paste", "--type", kind], most, wait));
    }
    if bytes.is_none() && present("DISPLAY") {
        let types = run_paste(&["xclip", "-selection", "clipboard", "-out", "-target", "TARGETS"], 64 * 1024, wait);
        bytes = types.as_deref().and_then(image_type).and_then(|kind| run_paste_bytes(&["xclip", "-selection", "clipboard", "-out", "-target", kind], most, wait));
    }
    let bytes = bytes?;
    let ending = image_ending(&bytes)?;
    Some((bytes, ending))
}

/// The picture type to ask for among the clipboard's offered `types`, one a
/// line: PNG first, as screenshots come, then the other common ones, then any.
pub fn image_type(types: &str) -> Option<&str> {
    let offered: Vec<&str> = types.lines().map(str::trim).collect();
    ["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp"]
        .into_iter()
        .find(|kind| offered.contains(kind))
        .or_else(|| offered.into_iter().find(|kind| kind.starts_with("image/")))
}

/// The ending a picture's bytes call for, from what they are, not what the
/// clipboard called them.
pub fn image_ending(bytes: &[u8]) -> Option<&'static str> {
    image::guess_format(bytes).ok()?.extensions_str().first().copied()
}

/// The bytes in osascript's answer for a picture: `«data PNGf89504E47…»`.
pub fn applescript_data(said: &[u8]) -> Option<Vec<u8>> {
    let said = std::str::from_utf8(said).ok()?.trim();
    let hex = said.strip_prefix("«data ")?.strip_suffix('»')?.get(4..)?;
    if hex.is_empty() || !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok()).collect()
}

/// One word of an F11 command, with each `{}` replaced by `value`. Built as an
/// OsString instead of with str::replace, which needs the path as text: a
/// non-UTF-8 name would gain a replacement character and name a missing file.
pub fn substitute(word: &str, value: &OsStr) -> OsString {
    let mut pieces = word.split("{}");
    let mut out = OsString::from(pieces.next().unwrap_or_default());
    for piece in pieces {
        out.push(value);
        out.push(piece);
    }
    out
}

/// Ask the terminal to set the system clipboard to `text` (OSC 52).
/// Unsupporting terminals ignore it, and it works over SSH, which is why it
/// beats linking a platform clipboard library.
pub fn set_system_clipboard(text: &str) {
    // Not from a test: the terminal running it would take the escape, and the
    // tester's clipboard would change.
    if cfg!(test) || text.len() > OSC52_MAX_BYTES {
        return;
    }
    let mut out = stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()));
    let _ = out.flush();
}

/// Minimal base64, only for the escape above.
fn base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut encoded = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let bytes = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let packed = (u32::from(bytes[0]) << 16) | (u32::from(bytes[1]) << 8) | u32::from(bytes[2]);

        encoded.push(ALPHABET[(packed >> 18) as usize & 63] as char);
        encoded.push(ALPHABET[(packed >> 12) as usize & 63] as char);
        encoded.push(if chunk.len() > 1 { ALPHABET[(packed >> 6) as usize & 63] as char } else { '=' });
        encoded.push(if chunk.len() > 2 { ALPHABET[packed as usize & 63] as char } else { '=' });
    }
    encoded
}

#[cfg(test)]
mod base64_tests {
    use super::base64;

    #[test]
    fn matches_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64("héllo\n".as_bytes()), "aMOpbGxvCg==");
    }
}

/// Expand tabs and neutralise control characters. Files can contain escape
/// sequences - a lossy view of a binary almost surely does - and passing them
/// to the terminal would execute them.
pub fn printable_line(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    for character in line.chars() {
        if character == '\t' {
            text.extend(std::iter::repeat_n(' ', crate::display::tab_width()));
        } else if character.is_control() {
            text.push('.');
        } else {
            text.push(character);
        }
    }
    text
}

/// Columns one character takes as printable_line draws it: a tab expanded, a
/// control character as its replacement '.', and a wide one as two.
pub fn char_display_width(character: char) -> usize {
    if character == '\t' {
        crate::display::tab_width()
    } else if character.is_control() {
        1
    } else {
        UnicodeWidthChar::width(character).unwrap_or(0)
    }
}

/// A line's width as the viewer draws it: tabs expanded, columns not bytes.
pub fn line_display_width(line: &str) -> usize {
    line.chars().map(char_display_width).sum()
}

/// The drawn column of the character at `char_col` - what horizontal scrolling
/// counts in. Not the character index: CJK text is twice as wide as long.
pub fn display_column(line: &str, char_col: usize) -> usize {
    line.chars().take(char_col).map(char_display_width).sum()
}

/// The colour hashed from an extension, for a light or dark background.
pub fn extension_color(ext: &str, light: bool) -> Color {
    // A simple hash of the extension's bytes.
    let hash: u32 = ext.bytes().fold(5381u32, |h, b| h.wrapping_mul(33).wrapping_add(b as u32));
    // Hue from 0 to 360, with high saturation and lightness for a bright look
    // on dark backgrounds - or low enough to read on light ones.
    let hue: f64 = (hash % 360) as f64;
    let (saturation, lightness): (f64, f64) = if light { (0.75, 0.32) } else { (0.7, 0.7) };
    // HSL to RGB.
    let c = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = lightness - c / 2.0;
    let (r1, g1, b1) = match hue as u32 {
        0..60 => (c, x, 0.0),
        60..120 => (x, c, 0.0),
        120..180 => (0.0, c, x),
        180..240 => (0.0, x, c),
        240..300 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color::Rgb(((r1 + m) * 255.0) as u8, ((g1 + m) * 255.0) as u8, ((b1 + m) * 255.0) as u8)
}

/// A name made safe to draw. A file name can hold any byte but '/' and NUL,
/// escape sequences and tabs included, and widgets pass text to the terminal as
/// is: an escape sequence would recolour the screen, move the cursor or clear
/// it, and a tab would push everything after it out of column. Control
/// characters become '.', as in the viewer, keeping one column per column so
/// the layout adds up.
pub fn printable_name(name: &str) -> String {
    if !name.chars().any(char::is_control) {
        return name.to_string();
    }
    name.chars().map(|character| if character.is_control() { '.' } else { character }).collect()
}

/// Shorten a path to its last `n` columns, marking the cut with "...". Walks
/// back by character: slicing at a byte offset splits multi-byte characters and
/// panics.
pub fn limit_path_string(path: &Path, n: usize) -> String {
    // A directory's name is as unrestricted as a file's, and this draws it.
    let path_string = printable_name(&path.display().to_string());
    if display_width(&path_string) <= n {
        return path_string;
    }

    let mut width = 0;
    let mut start = path_string.len();
    for (index, character) in path_string.char_indices().rev() {
        let character_width = UnicodeWidthChar::width(character).unwrap_or(0);
        if width + character_width > n {
            break;
        }
        width += character_width;
        start = index;
    }

    format!("...{}", &path_string[start..])
}

#[cfg(test)]
mod text_tests {
    use super::*;

    /// A time beyond the clock's range - a tmpfs file touched to the year
    /// 318857 - is shown as unknown in every format, instead of crashing fm84.
    #[test]
    fn a_time_past_what_the_clock_can_write_is_not_known() {
        use crate::options::DateFormat;
        let now = std::time::SystemTime::now();
        let far = std::time::UNIX_EPOCH + std::time::Duration::from_secs(9_999_999_999_999);
        for format in [DateFormat::Short, DateFormat::Iso, DateFormat::Relative] {
            let _ = format_modified(far, format, now);
            let _ = format_exact(far, format);
        }
        let _ = crate::attributes::format_time(far);
        assert_eq!(crate::fs_ops::zip_time_for_tests(far), None, "no zip time for it");
        // Before the clock's start, as far the other way.
        if let Some(long_ago) = std::time::UNIX_EPOCH.checked_sub(std::time::Duration::from_secs(9_999_999_999_999)) {
            let _ = format_modified(long_ago, DateFormat::Short, now);
            let _ = format_exact(long_ago, DateFormat::Iso);
        }
    }

    #[test]
    fn a_size_is_rounded_to_the_largest_unit_under_it() {
        // Binary, F11's default; no test turns decimal on.
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1 KiB");
        assert_eq!(format_size(10 * 1024 * 1024), "10 MiB");
        assert_eq!(format_size(3 << 30), "3 GiB");
        // Past the last unit the figure just grows.
        assert_eq!(format_size(1u64 << 50), "1024 TiB");
        // What rounds up to a whole unit is shown in it.
        assert_eq!(format_size(1024 * 1024 - 1), "1 MiB");
        assert_eq!(format_size(1023 * 1024 + 600), "1 MiB");
        assert_eq!(format_size(1023 * 1024 + 400), "1023 KiB");
    }

    #[test]
    fn thousands_are_marked_off_in_threes_from_the_right() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1 000");
        assert_eq!(grouped(12_345), "12 345");
        assert_eq!(grouped(1_234_567), "1 234 567");
        assert_eq!(grouped(u64::MAX), "18 446 744 073 709 551 615");
    }

    #[test]
    fn control_characters_in_a_name_are_drawn_as_dots() {
        assert_eq!(printable_name("plain.txt"), "plain.txt");
        assert_eq!(printable_name("日本語.txt"), "日本語.txt");
        assert_eq!(printable_name("a\tb\x1b[2J\n"), "a.b.[2J.");
        assert_eq!(display_width(&printable_name("x\x07y")), 3);
    }

    #[test]
    fn a_long_path_keeps_its_end() {
        let path = Path::new("/home/user/projects");
        assert_eq!(limit_path_string(path, 40), "/home/user/projects");
        assert_eq!(limit_path_string(path, 8), "...projects");
        // Wide characters count by their columns, and are never cut.
        assert_eq!(limit_path_string(Path::new("/日本語"), 4), "...本語");
        assert_eq!(limit_path_string(Path::new("/日本語"), 5), "...本語");
        // Control characters are made safe before measuring.
        assert_eq!(limit_path_string(Path::new("/tmp/a\x1bb"), 3), "...a.b");
    }

    #[test]
    fn an_extension_always_gets_the_same_colour() {
        assert_eq!(extension_color("rs", false), extension_color("rs", false));
        assert_ne!(extension_color("rs", false), extension_color("rs", true));
        assert_ne!(extension_color("rs", false), extension_color("toml", false));
    }

    #[test]
    fn a_line_is_made_safe_to_draw_and_measured_as_drawn() {
        // A tab is four columns unless F11 says otherwise.
        assert_eq!(printable_line("a\tb"), "a    b");
        assert_eq!(printable_line("\x1b[31mred"), ".[31mred");
        assert_eq!(line_display_width("a\tb"), 6);
        assert_eq!(line_display_width("日本"), 4);
    }

    #[test]
    fn a_word_without_braces_is_left_as_it_is() {
        assert_eq!(substitute("--wait", OsStr::new("/x")), "--wait");
        assert_eq!(substitute("{}{}", OsStr::new("ab")), "abab");
        assert_eq!(substitute("", OsStr::new("ab")), "");
    }
}

#[cfg(test)]
mod format_tests {
    use super::format_modified;
    use crate::options::DateFormat;
    use std::time::{Duration, SystemTime};

    #[test]
    fn a_relative_date_counts_back_from_now() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000);
        let ago = |seconds: u64| format_modified(now - Duration::from_secs(seconds), DateFormat::Relative, now);
        assert_eq!(ago(0), "just now");
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(60), "1 min ago");
        assert_eq!(ago(3599), "59 min ago");
        assert_eq!(ago(3600 * 5), "5 h ago");
        assert_eq!(ago(86_400 * 29), "29 days ago");
        assert_eq!(ago(86_400 * 60), "2 mo ago");
        assert_eq!(ago(86_400 * 800), "2 yr ago");
        // In the future.
        assert_eq!(format_modified(now + Duration::from_secs(90), DateFormat::Relative, now), "just now");
    }

    #[test]
    fn the_fixed_formats_fit_their_column() {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000);
        assert_eq!(format_modified(time, DateFormat::Short, time).len(), 14);
        assert_eq!(format_modified(time, DateFormat::Iso, time).len(), 16);
    }

    #[test]
    fn the_exact_form_follows_the_chosen_order() {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000);
        let iso = super::format_exact(time, DateFormat::Iso);
        assert_eq!(iso.len(), 19);
        assert!(iso.starts_with("20") && iso.as_bytes()[4] == b'-', "{iso}");
        let short = super::format_exact(time, DateFormat::Short);
        assert_eq!(short.len(), 17);
        assert_eq!(short.as_bytes()[2], b'/');
        assert_eq!(super::format_exact(time, DateFormat::Relative), short);
    }
}

#[cfg(all(test, unix))]
mod substitute_tests {
    use super::substitute;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn a_path_goes_in_as_the_bytes_it_is() {
        let path = OsStr::from_bytes(b"/tmp/caf\xe9.txt");
        assert_eq!(substitute("{}", path), path);
        assert_eq!(substitute("--file={}", path).as_bytes(), b"--file=/tmp/caf\xe9.txt");
        assert_eq!(substitute("{}:{}", path).as_bytes(), b"/tmp/caf\xe9.txt:/tmp/caf\xe9.txt");
        assert_eq!(substitute("nvim", path), "nvim");
    }
}

#[cfg(test)]
mod column_tests {
    use super::*;

    #[test]
    fn a_column_counts_what_each_character_is_drawn_as() {
        assert_eq!(display_column("abc", 2), 2);
        assert_eq!(display_column("日本語", 2), 4);
        // A tab is four columns unless F11 says otherwise, and a control
        // character is the one '.' drawn for it.
        assert_eq!(display_column("\tx", 1), 4);
        assert_eq!(display_column("\x1bx", 1), 1);
        assert_eq!(display_column("ab", 10), 2);
        assert_eq!(line_display_width("a\x07日"), 4);
    }
}

#[cfg(test)]
mod paste_tests {
    use super::{applescript_data, image_ending, image_type, paste_commands, run_paste};
    use std::time::{Duration, Instant};

    /// Wayland's own program first, then X11's; neither without a display.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_desktop_says_which_program_reads_the_clipboard() {
        let first = |wayland, x11| paste_commands(wayland, x11).iter().map(|command| command[0]).collect::<Vec<_>>();
        assert_eq!(first(true, true), ["wl-paste", "xclip", "xsel"]);
        assert_eq!(first(false, true), ["xclip", "xsel"]);
        assert!(first(false, false).is_empty());
    }

    /// A program's output as text; nothing if it fails, prints too much or
    /// non-UTF-8, is missing, or does not exit in time.
    #[cfg(unix)]
    #[test]
    fn a_paste_is_what_was_printed_in_time() {
        let wait = Duration::from_secs(2);
        assert_eq!(run_paste(&["sh", "-c", "printf 'héllo\\nworld'"], 100, wait).as_deref(), Some("héllo\nworld"));
        assert_eq!(run_paste(&["sh", "-c", "printf ''"], 100, wait).as_deref(), Some(""));
        assert_eq!(run_paste(&["sh", "-c", "printf hi; exit 1"], 100, wait), None);
        assert_eq!(run_paste(&["sh", "-c", "printf '\\377\\376'"], 100, wait), None);
        assert_eq!(run_paste(&["sh", "-c", "head -c 5000 /dev/zero"], 100, wait), None);
        assert_eq!(run_paste(&["fm84-no-such-program"], 100, wait), None);
        let started = Instant::now();
        assert_eq!(run_paste(&["sleep", "10"], 100, Duration::from_millis(200)), None);
        assert!(started.elapsed() < Duration::from_secs(5), "waited past its time");
    }

    /// Among what the clipboard offers, a picture: PNG first, then any.
    #[test]
    fn a_picture_is_asked_for_by_its_type() {
        assert_eq!(image_type("text/plain\nimage/jpeg\nimage/png\n"), Some("image/png"));
        assert_eq!(image_type("TARGETS\nimage/x-icon\n"), Some("image/x-icon"));
        assert_eq!(image_type("text/plain\nUTF8_STRING\n"), None);
    }

    /// A picture's ending comes from its bytes.
    #[test]
    fn a_picture_is_named_for_what_it_is() {
        assert_eq!(image_ending(b"\x89PNG\r\n\x1a\n...."), Some("png"));
        assert_eq!(image_ending(b"\xff\xd8\xff\xe0...."), Some("jpg"));
        assert_eq!(image_ending(b"plain text"), None);
    }

    /// osascript's way of printing a picture, read back as its bytes.
    #[test]
    fn a_picture_from_applescript_is_its_bytes() {
        assert_eq!(applescript_data("«data PNGf89504E47»\n".as_bytes()), Some(vec![0x89, 0x50, 0x4e, 0x47]));
        assert_eq!(applescript_data(b"\xc2\xabdata PNGf895\xc2\xbb"), None);
        assert_eq!(applescript_data(b"some text"), None);
    }
}
