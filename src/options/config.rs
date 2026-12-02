//! The config file: plain `key = value` lines, read leniently and written
//! whole, beside the session and bookmarks files.

use super::*;

/// A file's `key = value` lines, skipping blanks, comments and lines without
/// an equals sign.
pub(super) fn key_values(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" | "on" | "yes" => Some(true),
        "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

/// Written as the editor saves: beside the file, then renamed over it.
/// Writing in place, a crash or full disk could leave it empty, losing every
/// option, and two fm84s quitting at once could read each other's
/// half-written session.
pub(super) fn write_config_file(name: &str, contents: &str) -> io::Result<()> {
    // A test that changes an option must not overwrite the tester's config.
    if cfg!(test) {
        return Ok(());
    }
    let path = config_path(name).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, t!("No config directory")))?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::fs_ops::save_file(&path, contents.as_bytes())
}

/// `%APPDATA%\fm84\<name>` on Windows, `$XDG_CONFIG_HOME/fm84/<name>` or
/// `~/.config/fm84/<name>` everywhere else.
pub fn config_path(name: &str) -> Option<PathBuf> {
    let non_empty = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        non_empty("APPDATA")?
    } else {
        non_empty("XDG_CONFIG_HOME").or_else(|| non_empty("HOME").map(|home| home.join(".config")))?
    };
    Some(base.join("fm84").join(name))
}

impl Options {
    /// Read the config file. A missing file or a bad line leaves that setting
    /// at its default instead of refusing to start.
    pub fn load() -> Self {
        config_path("config").and_then(|path| fs::read_to_string(path).ok()).map(|text| Self::parse(&text)).unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        write_config_file("config", &self.serialize())
    }

    pub(super) fn parse(text: &str) -> Self {
        let mut options = Self::default();
        for (key, value) in key_values(text) {
            // A number in the range, or None otherwise.
            let number = |range: std::ops::RangeInclusive<u64>| value.parse::<u64>().ok().filter(|n| range.contains(n));
            let flag = |current: bool| parse_bool(value).unwrap_or(current);
            match key {
                "show_hidden" => options.show_hidden = flag(options.show_hidden),
                "sort" => {
                    options.sort_key = match value {
                        "name" => SortKey::Name,
                        "extension" => SortKey::Extension,
                        "size" => SortKey::Size,
                        "modified" => SortKey::Modified,
                        "info" => SortKey::Info,
                        _ => options.sort_key,
                    }
                }
                "sort_descending" => options.sort_descending = flag(options.sort_descending),
                "dirs_first" => options.dirs_first = flag(options.dirs_first),
                "case_sensitive" => options.case_sensitive = flag(options.case_sensitive),
                "column_ext" => options.column_ext = flag(options.column_ext),
                "column_size" => options.column_size = flag(options.column_size),
                "column_modified" => options.column_modified = flag(options.column_modified),
                "column_attributes" => options.column_attributes = flag(options.column_attributes),
                "column_info" => options.column_info = flag(options.column_info),
                "full_height_lines" => options.full_height_lines = flag(options.full_height_lines),
                "dir_brackets" => options.dir_brackets = flag(options.dir_brackets),
                "brief_left" => options.brief[0] = flag(options.brief[0]),
                "brief_right" => options.brief[1] = flag(options.brief[1]),
                "git_marks" => options.git_marks = flag(options.git_marks),
                "download_origin" => options.download_origin = flag(options.download_origin),
                "date_format" => {
                    options.date_format = match value {
                        "short" => DateFormat::Short,
                        "iso" => DateFormat::Iso,
                        "relative" => DateFormat::Relative,
                        _ => options.date_format,
                    }
                }
                "size_units" => {
                    options.size_units = match value {
                        "binary" => SizeUnits::Binary,
                        "decimal" => SizeUnits::Decimal,
                        _ => options.size_units,
                    }
                }
                "confirm_delete" => options.confirm_delete = flag(options.confirm_delete),
                "delete_to_trash" => options.delete_to_trash = flag(options.delete_to_trash),
                "confirm_copy_move" => options.confirm_copy_move = flag(options.confirm_copy_move),
                "verify_copies" => options.verify_copies = flag(options.verify_copies),
                "on_existing" => {
                    options.on_existing = match value {
                        "ask" => OnExisting::Ask,
                        "overwrite" => OnExisting::Overwrite,
                        "refuse" => OnExisting::Refuse,
                        "keep-both" => OnExisting::KeepBoth,
                        _ => options.on_existing,
                    }
                }
                "terminal" => options.terminal = value.to_string(),
                "editor" => options.editor = value.to_string(),
                "remember_dirs" => options.remember_dirs = flag(options.remember_dirs),
                "preview_on_start" => options.preview_on_start = flag(options.preview_on_start),
                "language" => {
                    options.language = match value {
                        "auto" => None,
                        key => crate::i18n::Language::from_key(key).or(options.language),
                    }
                }
                "theme" => options.theme = Theme::ALL.into_iter().find(|theme| theme.key() == value).unwrap_or(options.theme),
                "background" => {
                    options.theme_background = match value {
                        "theme" => true,
                        "terminal" => false,
                        _ => options.theme_background,
                    }
                }
                "icons" => {
                    options.icon_style = match value {
                        "nerd-font" => IconStyle::NerdFont,
                        "nerd-font-mono" => IconStyle::NerdFontMono,
                        "plain" => IconStyle::Plain,
                        _ => options.icon_style,
                    }
                }
                "corners" => {
                    options.corners = match value {
                        "square" => Corners::Square,
                        "rounded" => Corners::Rounded,
                        _ => options.corners,
                    }
                }
                "clock" => {
                    options.clock = match value {
                        "24" => Clock::Hours24,
                        "12" => Clock::Hours12,
                        "off" => Clock::Off,
                        _ => options.clock,
                    }
                }
                "cursor" => {
                    options.cursor = match value {
                        "bar" => CursorShape::Bar,
                        "block" => CursorShape::Block,
                        "underline" => CursorShape::Underline,
                        "classic" => CursorShape::Classic,
                        _ => options.cursor,
                    }
                }
                "cursor_blink" => options.cursor_blink = flag(options.cursor_blink),
                "outer_frame" => options.outer_frame = flag(options.outer_frame),
                "null_modem_ask" => options.null_modem_ask = flag(options.null_modem_ask),
                "outrun_bar" => options.outrun_bar = flag(options.outrun_bar),
                "burst_delete" => options.burst_delete = flag(options.burst_delete),
                "turbo" => options.turbo = flag(options.turbo),
                "animation" => options.animation = flag(options.animation),
                "focus_glow" => options.focus_glow = flag(options.focus_glow),
                "drive_led" => options.drive_led = flag(options.drive_led),
                "post_screen" => options.post_screen = flag(options.post_screen),
                "night_drive" => options.night_drive_minutes = number(0..=1440).unwrap_or(options.night_drive_minutes),
                "tab_width" => options.tab_width = number(1..=16).map_or(options.tab_width, |n| n as usize),
                "line_numbers" => options.line_numbers = flag(options.line_numbers),
                "git_gutter" => options.git_gutter = flag(options.git_gutter),
                "minimap" => {
                    options.minimap_width = match value {
                        "off" | "0" => 0,
                        "2" => 2,
                        "4" => 4,
                        _ => options.minimap_width,
                    }
                }
                "scroll_bar" => options.scroll_bar = ScrollBarStyle::ALL.into_iter().find(|style| style.key() == value).unwrap_or(options.scroll_bar),
                // Past 64 MiB the first parse alone would take about a minute.
                "highlight_limit_kib" => options.highlight_limit_kib = number(0..=65536).unwrap_or(options.highlight_limit_kib),
                "large_file_mib" => options.large_file_mib = number(1..=1_048_576).unwrap_or(options.large_file_mib),
                "image" => {
                    options.image_fill = match value {
                        "fit" => false,
                        "fill" => true,
                        _ => options.image_fill,
                    }
                }
                "image_backgrounds" => options.image_backgrounds = flag(options.image_backgrounds),
                "image_prefetch" => options.image_prefetch = flag(options.image_prefetch),
                _ => {}
            }
        }
        options
    }

    pub(super) fn serialize(&self) -> String {
        let sort = match self.sort_key {
            SortKey::Name => "name",
            SortKey::Extension => "extension",
            SortKey::Size => "size",
            SortKey::Modified => "modified",
            SortKey::Info => "info",
        };
        let date_format = match self.date_format {
            DateFormat::Short => "short",
            DateFormat::Iso => "iso",
            DateFormat::Relative => "relative",
        };
        let size_units = match self.size_units {
            SizeUnits::Binary => "binary",
            SizeUnits::Decimal => "decimal",
        };
        let icons = match self.icon_style {
            IconStyle::NerdFont => "nerd-font",
            IconStyle::NerdFontMono => "nerd-font-mono",
            IconStyle::Plain => "plain",
        };
        let clock = match self.clock {
            Clock::Hours24 => "24",
            Clock::Hours12 => "12",
            Clock::Off => "off",
        };
        let cursor = match self.cursor {
            CursorShape::Bar => "bar",
            CursorShape::Block => "block",
            CursorShape::Underline => "underline",
            CursorShape::Classic => "classic",
        };
        format!(
            "# fm84 options, written by the F11 dialog.\n\
             \n\
             # Panels\n\
             show_hidden = {}\n\
             sort = {}\n\
             sort_descending = {}\n\
             dirs_first = {}\n\
             case_sensitive = {}\n\
             column_ext = {}\n\
             column_size = {}\n\
             column_modified = {}\n\
             column_attributes = {}\n\
             # Filled by the commands in the columns file beside this one.\n\
             column_info = {}\n\
             # The lines between the columns down to the bottom of the panel.\n\
             full_height_lines = {}\n\
             # Directories as [name].\n\
             dir_brackets = {}\n\
             # Alt+F12: names alone, in as many columns as fit.\n\
             brief_left = {}\n\
             brief_right = {}\n\
             # M modified, S staged, ? untracked, ! ignored, U in conflict.\n\
             git_marks = {}\n\
             # The address a download came from, in the detail lines, as the browser\n\
             # kept it on the file.\n\
             download_origin = {}\n\
             # short, iso or relative.\n\
             date_format = {}\n\
             # binary (KiB) or decimal (kB).\n\
             size_units = {}\n\
             \n\
             # Behaviour\n\
             confirm_delete = {}\n\
             # F8 to the trash; Shift+F8 always deletes for good.\n\
             delete_to_trash = {}\n\
             confirm_copy_move = {}\n\
             # ask, overwrite or refuse, when a copy or move finds its name taken.\n\
             on_existing = {}\n\
             # Read each copied file back and compare its checksum with the original's.\n\
             verify_copies = {}\n\
             # Alt+Shift+N asks before taking files from another fm84.\n\
             null_modem_ask = {}\n\
             # Empty picks one automatically. {{}} stands for the directory.\n\
             terminal = {}\n\
             # Empty is the built-in editor. {{}} stands for the file, which otherwise goes last.\n\
             editor = {}\n\
             remember_dirs = {}\n\
             preview_on_start = {}\n\
             \n\
             # Appearance\n\
             # auto follows LANG; or en, bg, cs, da, de, el, es, fr, ga, hr, it, hu, mk, nl, nb, pl, pt, ro, sk, sl, sr-cyrl, sr, sv, tr.\n\
             language = {}\n\
             theme = {}\n\
             # theme paints the theme's own background; terminal keeps the terminal's.\n\
             background = {}\n\
             icons = {}\n\
             # The corners of every box: square or rounded.\n\
             corners = {}\n\
             # The line around the whole screen; false leaves its edges blank.\n\
             outer_frame = {}\n\
             # 24, 12 or off.\n\
             clock = {}\n\
             # bar, block or underline is the terminal's cursor; classic a reversed cell.\n\
             cursor = {}\n\
             cursor_blink = {}\n\
             # A job's progress as a car driving towards the sun.\n\
             outrun_bar = {}\n\
             # What is deleted for good bursts into pixels first.\n\
             burst_delete = {}\n\
             # Brighter neon, scanlines over the panels, the logo blinking.\n\
             turbo = {}\n\
             # The cursor sliding, rows coming up, popups wiping open, copies flashing.\n\
             animation = {}\n\
             # The panel in use outlined brighter, the other dimmed a shade.\n\
             focus_glow = {}\n\
             # A light in the top bar, flickering while a job reads or writes.\n\
             drive_led = {}\n\
             # Start as a PC of '84 did: memory counted, drives found.\n\
             post_screen = {}\n\
             # Left alone this many minutes, a drive down the neon grid until a\n\
             # key. 0 for never.\n\
             night_drive = {}\n\
             \n\
             # Viewer and editor\n\
             tab_width = {}\n\
             line_numbers = {}\n\
             # Beside the line numbers, what has changed against HEAD; who changed a line.\n\
             git_gutter = {}\n\
             # The whole text drawn small beside it, matches and differences lit:\n\
             # off, 2 or 4 columns wide.\n\
             minimap = {}\n\
             # heavy, double, dashed, block, shade or ascii.\n\
             scroll_bar = {}\n\
             # Zero turns syntax highlighting off.\n\
             highlight_limit_kib = {}\n\
             large_file_mib = {}\n\
             image = {}\n\
             image_backgrounds = {}\n\
             image_prefetch = {}\n",
            self.show_hidden,
            sort,
            self.sort_descending,
            self.dirs_first,
            self.case_sensitive,
            self.column_ext,
            self.column_size,
            self.column_modified,
            self.column_attributes,
            self.column_info,
            self.full_height_lines,
            self.dir_brackets,
            self.brief[0],
            self.brief[1],
            self.git_marks,
            self.download_origin,
            date_format,
            size_units,
            self.confirm_delete,
            self.delete_to_trash,
            self.confirm_copy_move,
            match self.on_existing {
                OnExisting::Ask => "ask",
                OnExisting::Overwrite => "overwrite",
                OnExisting::Refuse => "refuse",
                OnExisting::KeepBoth => "keep-both",
            },
            self.verify_copies,
            self.null_modem_ask,
            self.terminal,
            self.editor,
            self.remember_dirs,
            self.preview_on_start,
            self.language.map_or("auto", crate::i18n::Language::key),
            self.theme.key(),
            if self.theme_background { "theme" } else { "terminal" },
            icons,
            match self.corners {
                Corners::Square => "square",
                Corners::Rounded => "rounded",
            },
            self.outer_frame,
            clock,
            cursor,
            self.cursor_blink,
            self.outrun_bar,
            self.burst_delete,
            self.turbo,
            self.animation,
            self.focus_glow,
            self.drive_led,
            self.post_screen,
            self.night_drive_minutes,
            self.tab_width,
            self.line_numbers,
            self.git_gutter,
            if self.minimap_width == 0 { "off".to_string() } else { self.minimap_width.to_string() },
            self.scroll_bar.key(),
            self.highlight_limit_kib,
            self.large_file_mib,
            if self.image_fill { "fill" } else { "fit" },
            self.image_backgrounds,
            self.image_prefetch,
        )
    }
}
