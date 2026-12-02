//! Everything F11 can change, and the files fm84 keeps between runs.

use std::fs;
use std::io;
use std::path::PathBuf;

mod colors;
mod config;
mod jumps;
mod mixtapes;
mod rows;
mod scores;
mod session;
#[cfg(test)]
mod tests;

pub use self::{colors::*, config::*, jumps::*, mixtapes::*, rows::*, scores::*, session::*};

/// The file rows' sort key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Extension,
    Size,
    Modified,
    /// The `columns` file commands' output, as numbers where numeric.
    Info,
}

/// Which glyphs to draw. Nerd Font icons count as one cell but most Nerd Fonts
/// draw them across two, so the layout leaves room for the overflow; the Mono
/// variants draw them in one, where that room would push them off centre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconStyle {
    NerdFont,
    NerdFontMono,
    Plain,
}

impl IconStyle {
    /// Whether a glyph spills into the next cell.
    pub fn is_wide(self) -> bool {
        self == IconStyle::NerdFont
    }
}

/// The colour palette. The palettes live in `display`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Synthwave,
    Outrun,
    Vaporwave,
    HighContrast,
    Military,
    Picard,
    Pacman,
    Dracula,
    Monokai,
    Nord,
    GruvboxDark,
    SolarizedDark,
    TokyoNight,
    CatppuccinMocha,
    SolarizedLight,
    GruvboxLight,
    CatppuccinLatte,
    GithubLight,
}

impl Theme {
    /// In F11's order: fm84's own, then well-known dark schemes, then light
    /// ones.
    pub const ALL: [Theme; 18] = [
        Theme::Synthwave,
        Theme::Outrun,
        Theme::Vaporwave,
        Theme::HighContrast,
        Theme::Military,
        Theme::Picard,
        Theme::Pacman,
        Theme::Dracula,
        Theme::Monokai,
        Theme::Nord,
        Theme::GruvboxDark,
        Theme::SolarizedDark,
        Theme::TokyoNight,
        Theme::CatppuccinMocha,
        Theme::SolarizedLight,
        Theme::GruvboxLight,
        Theme::CatppuccinLatte,
        Theme::GithubLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Theme::Synthwave => "Synthwave",
            Theme::Outrun => "Outrun",
            Theme::Vaporwave => "Vaporwave",
            Theme::HighContrast => t!("High contrast"),
            Theme::Military => t!("Military"),
            Theme::Picard => "Picard",
            Theme::Pacman => "Pacman",
            Theme::Dracula => "Dracula",
            Theme::Monokai => "Monokai",
            Theme::Nord => "Nord",
            Theme::GruvboxDark => "Gruvbox Dark",
            Theme::SolarizedDark => "Solarized Dark",
            Theme::TokyoNight => "Tokyo Night",
            Theme::CatppuccinMocha => "Catppuccin Mocha",
            Theme::SolarizedLight => "Solarized Light",
            Theme::GruvboxLight => "Gruvbox Light",
            Theme::CatppuccinLatte => "Catppuccin Latte",
            Theme::GithubLight => "GitHub Light",
        }
    }

    /// Its name in the config file.
    fn key(self) -> &'static str {
        match self {
            Theme::Synthwave => "synthwave",
            Theme::Outrun => "outrun",
            Theme::Vaporwave => "vaporwave",
            Theme::HighContrast => "high-contrast",
            Theme::Military => "military",
            Theme::Picard => "picard",
            Theme::Pacman => "pacman",
            Theme::Dracula => "dracula",
            Theme::Monokai => "monokai",
            Theme::Nord => "nord",
            Theme::GruvboxDark => "gruvbox-dark",
            Theme::SolarizedDark => "solarized-dark",
            Theme::TokyoNight => "tokyo-night",
            Theme::CatppuccinMocha => "catppuccin-mocha",
            Theme::SolarizedLight => "solarized-light",
            Theme::GruvboxLight => "gruvbox-light",
            Theme::CatppuccinLatte => "catppuccin-latte",
            Theme::GithubLight => "github-light",
        }
    }
}

/// How the Modified column writes dates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DateFormat {
    /// 28/09/26 19:48
    Short,
    /// 2026-09-28 19:48
    Iso,
    /// 3 h ago
    Relative,
}

/// Powers of 1024 (KiB) or 1000 (kB).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SizeUnits {
    Binary,
    Decimal,
}

/// What a copy or move does when a target name is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnExisting {
    /// Stop and ask, naming what is in the way.
    Ask,
    /// Replace files and merge directories without asking.
    Overwrite,
    /// Refuse the whole transfer, as fm84 always did.
    Refuse,
    /// Keep the existing one, and write each file beside it under a new name.
    KeepBoth,
}

/// The corners of every box: square or rounded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Corners {
    Square,
    Rounded,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clock {
    Hours24,
    Hours12,
    Off,
}

/// The cursor in fields and the editor. All but Classic are the terminal's own
/// cursor, in that shape; Classic is a reversed cell, for terminals that cannot
/// change shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorShape {
    Bar,
    Block,
    Underline,
    Classic,
}

/// The viewer and editor scroll bar thumbs' glyphs. Heavy is the border's line
/// drawn thicker; ASCII is for fonts without box drawing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScrollBarStyle {
    Heavy,
    Double,
    Dashed,
    Block,
    Shade,
    Ascii,
}

impl ScrollBarStyle {
    pub const ALL: [ScrollBarStyle; 6] = [ScrollBarStyle::Heavy, ScrollBarStyle::Double, ScrollBarStyle::Dashed, ScrollBarStyle::Block, ScrollBarStyle::Shade, ScrollBarStyle::Ascii];

    /// The thumb of a vertical and of a horizontal bar. All one column wide in
    /// every terminal: none of East Asian ambiguous width.
    pub fn thumbs(self) -> (&'static str, &'static str) {
        match self {
            ScrollBarStyle::Heavy => ("┃", "━"),
            ScrollBarStyle::Double => ("║", "═"),
            ScrollBarStyle::Dashed => ("╏", "╍"),
            ScrollBarStyle::Block => ("█", "█"),
            ScrollBarStyle::Shade => ("▓", "▓"),
            ScrollBarStyle::Ascii => ("#", "#"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ScrollBarStyle::Heavy => t!("Heavy"),
            ScrollBarStyle::Double => t!("Double"),
            ScrollBarStyle::Dashed => t!("Dashed"),
            ScrollBarStyle::Block => t!("Block"),
            ScrollBarStyle::Shade => t!("Shade"),
            ScrollBarStyle::Ascii => "ASCII",
        }
    }

    /// Its name in the config file.
    pub(super) fn key(self) -> &'static str {
        match self {
            ScrollBarStyle::Heavy => "heavy",
            ScrollBarStyle::Double => "double",
            ScrollBarStyle::Dashed => "dashed",
            ScrollBarStyle::Block => "block",
            ScrollBarStyle::Shade => "shade",
            ScrollBarStyle::Ascii => "ascii",
        }
    }
}

// The values the stepped numeric options offer. A hand-edited config may hold
// another; it is kept, and the first step from it lands on the list.
const TAB_WIDTHS: [usize; 3] = [2, 4, 8];
/// The minimap widths F11 steps through, in columns; zero is off.
const MINIMAP_WIDTHS: [u16; 3] = [0, 2, 4];
/// Zero turns highlighting off.
const HIGHLIGHT_LIMITS_KIB: [u64; 4] = [0, 256, 512, 2048];
const LARGE_FILE_LIMITS_MIB: [u64; 3] = [16, 64, 256];
/// Zero turns the night drive off.
const NIGHT_DRIVE_MINUTES: [u64; 7] = [0, 1, 3, 5, 10, 15, 30];

/// Everything F11 can change, as stored in the config file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Options {
    pub show_hidden: bool,
    pub sort_key: SortKey,
    pub sort_descending: bool,
    pub dirs_first: bool,
    pub case_sensitive: bool,
    pub column_ext: bool,
    pub column_size: bool,
    pub column_modified: bool,
    pub column_attributes: bool,
    /// A column filled by the `columns` file's commands.
    pub column_info: bool,
    /// Column separators drawn the panel's full height, header and empty rows
    /// included, not only beside entries.
    pub full_height_lines: bool,
    /// Directory names drawn in brackets, `[src]`.
    pub dir_brackets: bool,
    /// Alt+F12's brief view, left panel then right: names alone, in as many
    /// columns as fit.
    pub brief: [bool; 2],
    /// Mark each entry's git status - modified, staged, untracked, ignored,
    /// conflicted - after its name.
    pub git_marks: bool,
    /// The address a download came from, as the browser kept it on the file,
    /// in the detail lines.
    pub download_origin: bool,
    pub date_format: DateFormat,
    pub size_units: SizeUnits,
    pub confirm_delete: bool,
    /// F8 moves to the system trash instead of deleting for good, which
    /// Shift+F8 still does.
    pub delete_to_trash: bool,
    pub confirm_copy_move: bool,
    pub on_existing: OnExisting,
    /// Read back each file a copy or move writes and compare its checksum with
    /// the source's - for USB sticks or network mounts that may corrupt data.
    pub verify_copies: bool,
    /// The F9 command. Empty picks one per platform, as before it was
    /// configurable; `{}` stands for the panel's directory.
    pub terminal: String,
    /// The F4 command. Empty means the built-in editor; `{}` stands for the
    /// file, which is otherwise appended.
    pub editor: String,
    /// Reopen both panels where they were at the last quit.
    pub remember_dirs: bool,
    pub preview_on_start: bool,
    /// The UI language; None for the environment's.
    pub language: Option<crate::i18n::Language>,
    pub theme: Theme,
    /// Paint the theme's background instead of drawing on the terminal's. A
    /// light theme needs it; on a dark terminal its text would vanish.
    pub theme_background: bool,
    pub icon_style: IconStyle,
    pub corners: Corners,
    /// The line around the whole screen. Off, its edges are blank while what is
    /// written on it (title, clock, F-keys) stays, and the inner lines between
    /// panels and bars reach the side.
    pub outer_frame: bool,
    /// Alt+Shift+N asks before accepting files from another fm84: who, how many
    /// and how big. Off, anyone who finds it listening may send.
    pub null_modem_ask: bool,
    pub clock: Clock,
    pub cursor: CursorShape,
    /// Whether the terminal cursor blinks; no effect on Classic.
    pub cursor_blink: bool,
    /// Job progress drawn as a car driving towards the sun.
    pub outrun_bar: bool,
    /// Rows deleted for good burst into pixels first.
    pub burst_delete: bool,
    /// Turbo: the theme's neon turned up, scanlines over the panels, and F1's
    /// logo blinking.
    pub turbo: bool,
    /// The cursor sliding, rows appearing, popups wiping open and a copy's new
    /// rows flashing.
    pub animation: bool,
    /// The inactive panel dimmed a shade, and the active one's borders
    /// brightened.
    pub focus_glow: bool,
    /// A floppy-drive light in the top bar: flickering while a job reads or
    /// writes, amber while it waits on a question.
    pub drive_led: bool,
    /// fm84 starts like a 1984 PC: memory counted, drives detected, then the
    /// panels.
    pub post_screen: bool,
    /// After this many idle minutes, the panels give way to a drive down the
    /// Outrun grid until the next key. Zero never does.
    pub night_drive_minutes: u64,
    pub tab_width: usize,
    /// The gutter in the viewer and editor.
    pub line_numbers: bool,
    /// The whole text drawn small beside it, in the viewer, editor and diff,
    /// this many columns wide. Zero, none.
    pub minimap_width: u16,
    /// Changes against HEAD beside the line numbers, and the line's last author
    /// in the status bar.
    pub git_gutter: bool,
    /// The scroll bar thumbs' glyphs.
    pub scroll_bar: ScrollBarStyle,
    /// The editor highlights files up to this size, in KiB; zero never.
    pub highlight_limit_kib: u64,
    /// The viewer and editor ask before loading files larger than this, in MiB.
    pub large_file_mib: u64,
    /// Whether a picture opens filling the viewer instead of fitting inside it.
    pub image_fill: bool,
    /// Colour each character's background as well as the character. A glyph
    /// alone lets the terminal show through the gaps in dark parts of a
    /// picture, losing their colour; a background keeps it, at about twice the
    /// escape sequences per frame.
    pub image_backgrounds: bool,
    /// Decode the pictures either side of the current one, so stepping through
    /// a folder does not wait for each. Costs a few megabytes and a thread that
    /// wakes only while a picture is open.
    pub image_prefetch: bool,
}

impl Default for Options {
    // fm84's behaviour before any of this was configurable.
    fn default() -> Self {
        Self {
            show_hidden: true,
            sort_key: SortKey::Extension,
            sort_descending: false,
            dirs_first: true,
            case_sensitive: false,
            column_ext: true,
            column_size: true,
            column_modified: true,
            column_attributes: true,
            column_info: false,
            full_height_lines: false,
            dir_brackets: true,
            brief: [false; 2],
            git_marks: true,
            download_origin: false,
            date_format: DateFormat::Short,
            size_units: SizeUnits::Binary,
            confirm_delete: true,
            delete_to_trash: true,
            confirm_copy_move: true,
            on_existing: OnExisting::Ask,
            verify_copies: false,
            terminal: String::new(),
            editor: String::new(),
            remember_dirs: false,
            preview_on_start: false,
            language: None,
            theme: Theme::Synthwave,
            theme_background: true,
            icon_style: IconStyle::NerdFont,
            corners: Corners::Square,
            outer_frame: true,
            null_modem_ask: true,
            clock: Clock::Hours24,
            cursor: CursorShape::Bar,
            cursor_blink: true,
            outrun_bar: false,
            burst_delete: false,
            turbo: false,
            animation: false,
            focus_glow: false,
            drive_led: false,
            post_screen: false,
            night_drive_minutes: 0,
            tab_width: 4,
            line_numbers: true,
            minimap_width: 2,
            git_gutter: true,
            scroll_bar: ScrollBarStyle::Heavy,
            highlight_limit_kib: 512,
            large_file_mib: 64,
            image_fill: false,
            image_backgrounds: true,
            image_prefetch: true,
        }
    }
}

impl Options {
    pub fn highlight_limit_bytes(&self) -> u64 {
        self.highlight_limit_kib * 1024
    }

    pub fn large_file_bytes(&self) -> u64 {
        self.large_file_mib * 1024 * 1024
    }
}
