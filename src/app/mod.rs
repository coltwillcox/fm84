//! fm84's state and behaviour, apart from drawing and key reading: the panels,
//! dialogs, viewer and editor, and the background jobs.

use crate::background::{Latest, Watch, WatchEvent};
use crate::fs_ops::{Clash, Description, Mount, Progress, Reply, Shortfall, Step, Transfer, copy_path, count_entries, delete_path, disk_usage, get_current_dir, load_directory_rows, measure, move_path, nearest_existing_dir, path_exists, rename_in_place};
use crate::options::{OPTION_ROWS, OptionRow, Options, SortKey};
use crate::strip::{Strip, StripHit};
use crate::viewer::Preview;
use crate::viewer::{ViewMode, ViewerState};
use image::DynamicImage;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::TableState;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant, SystemTime};

mod animation;
mod archives;
mod attribute_form;
mod basket;
mod bookmarks;
mod branches;
mod compare;
mod dir_edit;
mod dossier;
mod duplicates;
mod editing;
mod explosion;
mod filter;
mod find;
mod find_files;
mod flat;
mod ghosts;
mod git_gutter;
mod git_marks;
mod git_stage;
mod history;
mod impostors;
mod info_column;
mod jobs;
mod listing;
mod multi_rename;
mod night_drive;
mod null_modem;
mod open_with;
mod palette;
mod paste;
mod phone_clipboard;
mod post;
mod preview;
mod receive;
mod remote;
mod selection;
mod settings;
mod share;
mod space_map;
mod sync;
mod tabs;
#[cfg(test)]
mod tests;
mod text_input;
mod time_machine;
mod trash_folder;
mod tree;
mod treemap;
mod undo;
mod user_menu;
mod viewing;

pub use self::{
    animation::*, archives::*, attribute_form::*, basket::*, branches::*, dir_edit::*, dossier::*, duplicates::*, editing::*, explosion::*, filter::*, find_files::*, flat::*, ghosts::*, git_gutter::*, git_marks::*, git_stage::*, history::*, impostors::*,
    info_column::*, jobs::*, listing::*, multi_rename::*, null_modem::*, open_with::*, palette::*, paste::*, phone_clipboard::*, post::*, preview::*, receive::*, remote::*, selection::*, share::*, sync::*, tabs::*, text_input::*, tree::*, undo::*,
    user_menu::*, viewing::*,
};

/// What the status bar prompt asks for: in the viewer or editor, a search term
/// or a line number; in a panel, a selection pattern.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PromptKind {
    Find,
    GoToLine,
    /// A byte's offset, in the hex editor.
    GoToOffset,
    Select,
    Deselect,
    /// What to replace, in the editor.
    Replace,
    /// The replacement.
    ReplaceWith,
    /// Ctrl+L: a path for the panel, typed over the panel's own on the line
    /// above it, not at the screen's foot.
    GoTo,
    /// Ctrl+S: a pattern narrowing the active panel as it is typed.
    Filter,
}

/// What fills the space between the top and bottom bars: the two panels, or a
/// file in the viewer or editor. One at a time by construction - the open file
/// lives here and nowhere else.
pub enum Screen {
    Panels,
    Viewer(ViewerState),
    Editor(EditorState),
    /// Shift+F3: two files side by side.
    Diff(crate::diff::DiffState),
    /// Alt+U: the active panel's entries as blocks sized by their space.
    Treemap,
}

/// The pack dialog's rows, in Up/Down order.
pub const PACK_NAME_ROW: usize = 0;
pub const PACK_LEVEL_ROW: usize = 1;
pub const PACK_SEPARATE_ROW: usize = 2;
pub const PACK_MOVE_ROW: usize = 3;
pub const PACK_LEAVE_OUT_ROW: usize = 4;
pub const PACK_PASSWORD_ROW: usize = 5;
pub const PACK_AGAIN_ROW: usize = 6;
pub const PACK_ROWS: usize = 7;

/// Alt+P: what is packed, the archive name - or, one-for-each, the target as
/// `dir/*.zip` - and how.
pub struct PackForm {
    pub sources: Vec<(PathBuf, bool)>,
    pub input: TextInput,
    /// The archive's name before its ending, in its own bytes.
    pub base: OsString,
    /// The directory the field opened in, and as it was shown. While the
    /// field starts with `dir_shown`, the archive goes into `dir`: a path
    /// that is not UTF-8 is shown only near enough.
    pub dir: PathBuf,
    pub dir_shown: String,
    /// The focused row.
    pub focus: usize,
    pub level: crate::fs_ops::PackLevel,
    /// One archive per selected entry, named after it.
    pub separate: bool,
    /// Delete the sources once packed.
    pub move_after: bool,
    /// Exclusion patterns: `.git;*.o;target/`.
    pub leave_out: TextInput,
    /// For a zip or 7z, the encryption password; typed twice.
    pub password: TextInput,
    pub again: TextInput,
}

impl PackForm {
    /// The focused row's text field, if it has one.
    pub fn field_mut(&mut self) -> Option<&mut TextInput> {
        match self.focus {
            PACK_NAME_ROW => Some(&mut self.input),
            PACK_LEAVE_OUT_ROW => Some(&mut self.leave_out),
            PACK_PASSWORD_ROW => Some(&mut self.password),
            PACK_AGAIN_ROW => Some(&mut self.again),
            _ => None,
        }
    }

    pub fn on_field(&self) -> bool {
        matches!(self.focus, PACK_NAME_ROW | PACK_LEAVE_OUT_ROW | PACK_PASSWORD_ROW | PACK_AGAIN_ROW)
    }
}

/// Alt+L's dialog rows, in Up/Down order. Unlocking has no Again.
pub const LOCK_INTO_ROW: usize = 0;
pub const LOCK_PASSWORD_ROW: usize = 1;
pub const LOCK_AGAIN_ROW: usize = 2;

/// Alt+L: the selection locked with a password, or - if all are locked files -
/// unlocked; and the destination directory.
pub struct LockForm {
    pub sources: Vec<(PathBuf, bool)>,
    pub unlock: bool,
    pub input: TextInput,
    /// The directory the field opened on, and as it was shown. While the
    /// field is unchanged, `default` is used, as in F5's dialog.
    pub default: PathBuf,
    pub opened_with: String,
    /// The focused row.
    pub focus: usize,
    pub password: TextInput,
    /// Typed twice to lock: a typo would lock it for good.
    pub again: TextInput,
    /// Reopened after a wrong password.
    pub wrong: bool,
}

impl LockForm {
    /// The dialog on `sources`, into `default`, focused on the password.
    pub fn new(sources: Vec<(PathBuf, bool)>, unlock: bool, default: PathBuf) -> Self {
        let opened_with = default.to_string_lossy().into_owned();
        let mut input = TextInput::new();
        input.set(opened_with.clone());
        LockForm {
            sources,
            unlock,
            input,
            default,
            opened_with,
            focus: LOCK_PASSWORD_ROW,
            password: TextInput::new(),
            again: TextInput::new(),
            wrong: false,
        }
    }

    pub fn rows(&self) -> usize {
        if self.unlock { LOCK_AGAIN_ROW } else { LOCK_AGAIN_ROW + 1 }
    }

    /// The focused row's text field: every row has one.
    pub fn field_mut(&mut self) -> &mut TextInput {
        match self.focus {
            LOCK_INTO_ROW => &mut self.input,
            LOCK_PASSWORD_ROW => &mut self.password,
            _ => &mut self.again,
        }
    }
}

/// An encrypted archive's password, asked before what reads it - entering,
/// extracting, writing into - which proceeds once given.
pub struct PasswordAsk {
    pub archive: PathBuf,
    pub input: TextInput,
    /// The previous one did not open it.
    pub wrong: bool,
    pub then: Box<dyn FnOnce(&mut AppState)>,
}

/// The one open dialog, if any, with what it is asking about. Only one can be
/// open, and each handles its own keys, so nothing behind it acts on a key
/// meant for it.
pub enum Dialog {
    /// F1.
    Help,
    /// F11. `editing` holds a text option while it is being typed.
    Options { editing: Option<TextInput> },
    /// F2, typed over the name in the panel.
    Rename(TextInput),
    /// F7 makes a directory, Shift+F4 an empty file.
    Create { is_dir: bool, input: TextInput },
    /// F8: what to delete, as paths - a non-UTF-8 name alone could not be
    /// joined back to its file - and whether to trash or delete for good.
    Delete { items: Vec<(PathBuf, bool)>, to_trash: bool },
    /// F5 or F6 awaiting confirmation, the destination typed into `input`. It
    /// opens on the other panel's directory - plus the file name, for a single
    /// file - with `default` the real path and `opened_with` as shown: a
    /// non-UTF-8 path is shown only near enough, so while the field is
    /// unchanged, `default` is used.
    Transfer {
        sources: Vec<(PathBuf, bool)>,
        is_copy: bool,
        input: TextInput,
        opened_with: String,
        default: PathBuf,
        /// The single file is a first piece, and the copy joins them all - to
        /// any name but a first piece's.
        join: bool,
    },
    /// Ctrl+Shift+F5 awaiting confirmation: a symlink to each of `sources` at
    /// `input` - or a hard link, toggled with Tab. Opened and parsed like
    /// Transfer, except that a lone directory is named like a file - the link
    /// is the new entry, not something to go inside it.
    Symlink {
        sources: Vec<(PathBuf, bool)>,
        input: TextInput,
        opened_with: String,
        default: PathBuf,
        hard: bool,
    },
    /// Alt+F9: where to extract a whole archive. `default` is the directory it
    /// opened on, `opened_with` as shown: while the field is unchanged,
    /// `default` is used, as in F5's dialog.
    Extract { archive: PathBuf, input: TextInput, default: PathBuf, opened_with: String },
    /// Alt+P: the target archive, its format from the name's ending, and how.
    Pack(Box<PackForm>),
    /// An encrypted archive's password, and the pending action.
    Password(Box<PasswordAsk>),
    /// Alt+L: the selection to lock with a password, or to unlock.
    Lock(Box<LockForm>),
    /// Ctrl+P: every action with its key, narrowed as words are typed.
    Palette(Box<PaletteView>),
    /// Alt+H: computed checksums, or a verified checksum file.
    Checksums(Box<ChecksumView>),
    /// Ctrl+E's plan, saved from the editor and awaiting Enter.
    DirEdit(Box<EditPlan>),
    /// R on Alt+G: the revision to open as a folder - a branch, tag, `HEAD~3`,
    /// `stash@{0}`.
    Revision(Box<RevisionList>),
    /// Alt+R: a directory's dossier.
    Dossier(Box<DossierView>),
    /// Alt+G on the selection: what git should do, and whether discarding its
    /// changes is being confirmed.
    Git { items: Vec<(PathBuf, bool)>, discarding: bool },
    /// A file big enough to ask about before opening.
    LargeFile(LargeFile),
    /// Unsaved edits, on leaving the editor. `then_quit` when F10 asked, so
    /// answering Save or Discard also quits.
    SaveChanges { then_quit: bool },
    /// Something else changed the editor's file since it was opened, and saving
    /// would overwrite that: asked first. `then` is what the save was heading
    /// to, done once answered with a save.
    DiskChanged { then: AfterSave, opened: Option<DiskStamp>, now: Option<DiskStamp> },
    /// Alt+F1 or Alt+F2: the choosing panel, and the highlighted mount.
    DrivePicker { side: Side, index: usize },
    /// The prompt at the screen's foot, asking for a search term, a line number
    /// or a selection pattern - or, for Ctrl+L, the panel's path, edited in
    /// place.
    Prompt(PromptKind, TextInput),
    /// Alt+F7: the query, then the results.
    FindFiles(Box<FindFiles>),
    /// Ctrl+D: the bookmarks, and the highlighted one.
    Bookmarks { list: Vec<PathBuf>, index: usize },
    /// Alt+Shift+B: the mixtapes, the highlighted one, and a name being typed.
    Mixtapes(Box<MixtapeList>),
    /// Alt+Down: visited directories, narrowed by typing.
    History(Box<HistoryList>),
    /// Alt+M: the user's own commands.
    UserMenu(Box<UserMenu>),
    /// F2 with a selection: every selected name changed by one pattern.
    MultiRename(Box<MultiRename>),
    /// Alt+S: the panels' directories compared recursively, and the plan of
    /// copies and deletes.
    Sync(Box<SyncPlan>),
    /// Alt+O: the programs that can open the entry under the cursor.
    OpenWith(Box<OpenWith>),
    /// Alt+Q: the selection, served for a phone to scan and download.
    Share(Box<ShareView>),
    /// Alt+Shift+Q: the active panel's directory, receiving from a phone.
    Receive(Box<ReceiveView>),
    /// Alt+W: the remote's code, for a phone to scan. The remote itself is
    /// AppState::remote, and keeps running with this closed.
    Remote,
    /// Alt+V: the clipboard shared with a phone, both ways.
    PhoneClipboard(Box<ClipboardView>),
    /// Alt+Shift+N: the active panel's directory, receiving from another fm84.
    NullModemListen(Box<ListenView>),
    /// Alt+N: the listening fm84s, to send the selection to one.
    NullModemPick(Box<PickView>),
    /// A click on a panel's git branch: the branches, to switch.
    Branches(Box<BranchList>),
    /// Alt+A: the selection's permissions, owner, group and modified time.
    Attributes(Box<AttributesForm>),
    /// Replacing in the editor match by match: the selected one is being asked
    /// about. `stop_at` is the start, where it stops after wrapping around the
    /// file; `wrapped` says it has.
    Replacing { stop_at: (usize, usize), wrapped: bool, replaced: usize },
}

impl Dialog {
    /// True for dialogs drawn as a popup, which nothing behind may answer for -
    /// not even the mouse. The rename field sits in the panel, where a click
    /// cancels it; the foot prompt and drive strip leave the panels clickable.
    pub(crate) fn is_popup(&self) -> bool {
        !matches!(self, Dialog::Rename(_) | Dialog::Prompt(..) | Dialog::DrivePicker { .. })
    }
}

pub struct AppState {
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    /// An error to show, over the screen and any dialog.
    pub error: Option<String>,
    /// F11's settings, loaded from the config file at startup.
    pub options: Options,
    /// The options popup's highlighted row.
    pub options_cursor: usize,
    /// F1's scroll.
    pub help_scroll: usize,
    /// A file F4 is handing to an external editor. The main loop runs it, as
    /// only it can hand over and reclaim the terminal.
    pub external_edit: Option<PathBuf>,
    /// An Alt+M command, for the main loop to hand the terminal to.
    pub user_command: Option<UserCommand>,
    /// F12: the opposite panel previews the cursor's entry.
    pub show_preview: bool,
    pub preview: Option<PreviewState>,
    /// The editor clipboard. Internal, so it works in a bare TTY too.
    pub clipboard: String,
    /// The drive strips' mounts, kept current by a watcher thread.
    pub mounts: Vec<Mount>,
    pub active_side: Side,
    /// What each panel shows, all of which moves with it when Ctrl+U swaps.
    pub left: Panel,
    pub right: Panel,
    pub drawn: Drawn,
    pub recall: Recall,
    pub workers: Workers,
    /// The filter when Ctrl+S's prompt opened, for Esc to restore.
    pub filter_before: String,
    pub search_input: String,
    /// Whether find_term's matches are marked. On from the first search until
    /// the viewer or editor closes.
    pub find_shown: bool,
    /// The last search's result - "Not found", or that it wrapped - or what
    /// Ctrl+C copied in a panel, shown in the status bar until the next key.
    pub find_note: Option<String>,
    /// Alt+Shift+I's verdicts on the files it fed to a panel, by path.
    pub impostors: HashMap<PathBuf, Verdict>,
    pub dir_sizes: HashMap<PathBuf, u64>,
    /// Every directory either panel visited this run, newest first, for
    /// Alt+Down.
    pub visited: Vec<PathBuf>,
    /// The last panel press, for double clicks.
    pub last_click: Option<crate::input::LastClick>,
    /// The scroll bar whose thumb the left button grabbed, as it was then, and
    /// the grab offset from the thumb's start - followed until release.
    pub bar_drag: Option<(crate::scroll_bar::ScrollBar, usize)>,
    /// Whether the left button is held after pressing on the minimap, the view
    /// following the pointer.
    pub map_drag: bool,
    /// Each side's drive strip as drawn, and which drives it shows.
    pub drive_strips: [Strip; 2],
    /// `user@host` for the top border, and whether that is root.
    pub user_at_host: (String, bool),
    /// Pictures read around the one on screen, while F11 enables it.
    pub image_cache: ImageCache,
    /// The entry under the cursor, detailed under the panels.
    pub cursor_detail: Option<CursorDetail>,
    /// F10 was pressed during a job. The job continues; a second press quits.
    /// Cleared when the job ends, so it only covers one.
    pub quit_armed: bool,
    /// The quit was Shift+F10: leave without telling `cd84` where, so the shell
    /// stays put. Set by every F10, so the last decides.
    pub stay_put: bool,
    /// The recent jobs' journals, latest last, for Ctrl+Z.
    pub undo: Vec<Undo>,
    /// Alt+W: a phone driving fm84, while running.
    pub remote: Option<Box<RemoteView>>,
    /// Ctrl+V: the clipboard on its way into a file.
    pub pasting: Option<Pasting>,
    /// Alt+B's mixtapes: named baskets kept across runs, one playing - the one
    /// Alt+B adds to.
    pub tapes: crate::options::Mixtapes,
    /// Every directory visited, across runs, for Alt+J.
    pub jumps: crate::options::Jumps,
    /// The Info column commands' output, keyed by file state and command, so a
    /// reread reruns nothing.
    pub info_cache: HashMap<(PathBuf, u64, Option<SystemTime>, String), String>,
    /// F1's lifetime high scores.
    pub scores: crate::options::Scores,
    /// Rows bursting before a permanent delete removes them.
    pub explosion: Option<Explosion>,
    /// The last copy or move's new rows, glowing briefly with F11's Animation
    /// on.
    pub flash: Option<Flash>,
    /// F11's git gutter for the file in the viewer or editor.
    pub git_gutter: Option<GitGutter>,
    /// When input (key, paste or mouse) last arrived, for the night drive.
    pub last_input: Instant,
    /// When the night drive began, while it fills the screen.
    pub night_drive: Option<Instant>,
    /// F11's POST screen, while it shows at startup.
    pub post: Option<Box<Post>>,
}

#[derive(Debug, Clone)]
pub struct Item {
    /// The filesystem's name. On Unix that is bytes, not necessarily UTF-8 -
    /// files from old archives or foreign disks often are not. Every operated
    /// path is built from this, never the strings beside it: those come from
    /// `to_string_lossy`, which inserts replacement characters, and a path
    /// joined from that names a missing file.
    pub name_os: OsString,
    /// The whole name as shown, sorted, searched and selected.
    pub name_full: String,
    pub name: String,
    pub extension: String,
    pub is_dir: bool,
    /// A symbolic link, listed as its target - a link to a directory is a
    /// directory here, and is_dir says so.
    pub is_symlink: bool,
    pub size: String,
    pub size_bytes: u64,
    pub modified_at: Option<SystemTime>,
    pub attributes: String,
}

impl Item {
    /// This entry's path, inside the directory it was listed from.
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(&self.name_os)
    }

    /// The name's last component as shown: the name itself, or under Ctrl+B the
    /// file's own name without its directories.
    pub fn leaf(&self) -> &str {
        self.name_full.rsplit(std::path::is_separator).next().unwrap_or(&self.name_full)
    }

    /// The `..` row that starts a listing. Identified by the filesystem's name,
    /// never `name`: that is a file's stem, and the stem of a file named `...`
    /// is `..`.
    pub fn is_parent(&self) -> bool {
        self.name_os == ".."
    }
}

/// Which of the two panels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    // The positions in a `[left, right]` pair.
    Left = 0,
    Right = 1,
}

impl Side {
    /// Both, left first.
    pub const BOTH: [Side; 2] = [Side::Left, Side::Right];

    /// Left when `left` holds, else right: for a side derived from a position,
    /// such as a click.
    pub fn left_if(left: bool) -> Side {
        if left { Side::Left } else { Side::Right }
    }

    pub fn is_left(self) -> bool {
        self == Side::Left
    }
}

/// One value per side, as `[left, right]`, indexed by side.
impl<T> std::ops::Index<Side> for [T; 2] {
    type Output = T;

    fn index(&self, side: Side) -> &T {
        &self[side as usize]
    }
}

impl<T> std::ops::IndexMut<Side> for [T; 2] {
    fn index_mut(&mut self, side: Side) -> &mut T {
        &mut self[side as usize]
    }
}

/// `!side` is the other panel.
impl std::ops::Not for Side {
    type Output = Side;

    fn not(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

/// One panel: its directory and what it shows of it.
pub struct Panel {
    pub dir: PathBuf,
    pub state: TableState,
    pub children: Vec<Item>,
    /// Ctrl+S: the panel's filter, if any.
    pub filter: Option<PanelFilter>,
    /// Ctrl+B: the directory the panel lists all files under, if any.
    pub flat: Option<Flat>,
    /// The panel entries' git status.
    pub git: PanelGit,
    /// The `columns` file commands' output for them.
    pub info: PanelInfo,
    // Keyed by file name, not row index: a reload can re-sort rows, and an
    // index would then point at another file than the user picked. The
    // filesystem's name, not the shown one: two non-UTF-8 names can read alike,
    // and picking one would pick both.
    pub selected: HashSet<OsString>,
    // The panel's tabs, and its tab strip as drawn.
    pub tabs: Tabs,
    // The panel's directory still loading after the UI stopped waiting. The
    // panel shows its old contents until it lands.
    pub listing: Option<PendingListing>,
    // Watches the directory for changes and its filesystem's free space.
    // Dropping it stops it.
    watch: Option<Watch>,
    // Changed on disk since read, to reread once nothing is open over it.
    stale: bool,
    // (used, total) bytes for the panel's filesystem.
    pub disk: Option<(u64, u64)>,
    /// The git branch of the panel's directory, shown after its path.
    pub branch: Option<String>,
    /// The archive the panel's directory goes through, if inside one, as its
    /// listing found it. Read-only there: every writer checks this first, never
    /// the disk.
    pub archive: Option<PathBuf>,
    /// Alt+Shift+Enter's space map: the directory it was requested in. The bars
    /// show while the panel is there, and return with it.
    pub space_map: Option<PathBuf>,
    /// Alt+F10: the panel drawn as its drive's directory tree.
    pub tree: Option<Tree>,
}

/// A panel in the brief view, as drawn: entries run down each column, then on
/// to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BriefGrid {
    /// Where the entries are, below the heading.
    pub area: Rect,
    /// Entries down a column, and columns across.
    pub rows: usize,
    pub columns: usize,
    /// A column's width, without the line after it.
    pub column_width: u16,
    /// The first entry shown.
    pub start: usize,
}

impl BriefGrid {
    /// How many entries show, of `total`.
    pub fn shown(&self, total: usize) -> usize {
        total.saturating_sub(self.start).min(self.rows * self.columns)
    }

    /// The cell of the `slot`th entry shown, counted down each column then
    /// across.
    pub fn cell(&self, slot: usize) -> Rect {
        let (across, down) = (slot / self.rows, slot % self.rows);
        Rect::new(self.area.x + across as u16 * (self.column_width + 1), self.area.y + down as u16, self.column_width, 1).intersection(self.area)
    }

    /// The entry drawn at `column`, `row` on screen, if that is inside the
    /// entries' area. It may be past the last entry.
    pub fn entry_at(&self, column: u16, row: u16) -> Option<usize> {
        if !self.area.contains(ratatui::layout::Position::new(column, row)) {
            return None;
        }
        let across = usize::from((column - self.area.x) / (self.column_width + 1)).min(self.columns - 1);
        Some(self.start + across * self.rows + usize::from(row - self.area.y))
    }
}

/// What the last frame drew, where, and with how much room: written while
/// drawing, read by keys and mouse, which would otherwise recompute the layout.
#[derive(Default)]
pub struct Drawn {
    /// F1's visible rows - the keys' page size, and short of the end, as
    /// help_rows counts it, their limit.
    pub help_room: usize,
    /// F1's total rows, over-wide lines wrapped - the keys' scroll limit. None
    /// before first drawn.
    pub help_rows: Option<usize>,
    /// F11's visible lines, headings included - PageUp and PageDown's step.
    pub options_room: usize,
    /// The line F11's list was last drawn from, so it stays while the cursor
    /// moves within view.
    pub options_first: usize,
    /// A panel's visible rows - PageUp and PageDown's step.
    pub page_size: u16,
    /// The top border's clock, as last drawn.
    pub cached_clock: String,
    /// The line between the panels, and the height it was built for.
    pub cached_separator_height: u16,
    pub cached_separator: String,
    /// The viewer text's visible rows and columns.
    pub viewer_viewport_height: usize,
    pub viewer_viewport_width: usize,
    /// The editor text's visible rows.
    pub editor_viewport_height: usize,
    /// Bytes on a row of the hex editor, as fits its width, and its offset's
    /// digits - none on the narrowest.
    pub hex_per_line: usize,
    pub hex_offset_digits: usize,
    /// The diff's visible rows, and each side's text width.
    pub diff_viewport_height: usize,
    pub diff_viewport_width: usize,
    /// How many Find files results were last shown - PageUp and PageDown's
    /// step.
    pub find_files_page: usize,
    /// Each side's table, for clicks to find rows.
    pub table_areas: [Rect; 2],
    /// Alt+U's blocks as last drawn, for arrows and clicks.
    pub treemap: Vec<(crate::treemap::Tile, Rect)>,
    /// The entry each side's table starts at - its drawn offset, from which
    /// clicks are counted.
    pub table_starts: [usize; 2],
    /// Each side's brief view as last drawn, when it shows one - for keys
    /// and clicks to find entries among its columns.
    pub brief: [Option<BriefGrid>; 2],
    /// Where each side's tree drew its rows, if shown, and the first row's
    /// index - for clicks to find their directory.
    pub tree_rows: [Option<(Rect, usize)>; 2],
    /// The panels' path row, where a click edits a path as Ctrl+L does.
    pub path_bar_area: Rect,
    /// Alt+A's fields as last drawn: each row, and its text's starting column,
    /// for clicks.
    pub attribute_rows: Vec<(Rect, u16)>,
    /// The bottom F-key labels as last drawn, and their keys.
    pub fkey_hits: Vec<(Rect, u8)>,
    /// Each panel's git branch on the path bar, left then right, as last drawn;
    /// a click there lists the branches.
    pub branch_hits: [Option<Rect>; 2],
    /// Alt+W's "Remote" mark beside the clock, as last drawn - a click shows
    /// the remote's code, like Alt+W.
    pub remote_hit: Option<Rect>,
    /// The branch list's rows as last drawn, and each row's branch.
    pub branch_rows: Vec<(Rect, usize)>,
    /// Both panels' click-to-sort column headings, as last drawn.
    pub sort_headers: Vec<(Rect, SortKey)>,
    /// The editor's text area, for clicks and drags to place the cursor.
    pub editor_content_area: Rect,
    /// The viewer's text area, for clicks and drags to select, or to grab a
    /// picture.
    pub viewer_content_area: Rect,
    /// The viewer or editor scroll bars, as last drawn.
    pub scroll_bars: Vec<crate::scroll_bar::ScrollBar>,
    /// The minimap beside the viewer, editor or diff text, as last drawn, for
    /// clicks and drags.
    pub minimap: Option<crate::minimap::Minimap>,
    /// What F11's Animation last drew, for the next frame to continue from.
    pub motion: Motion,
}

impl Drawn {
    /// The viewer text's visible rows, as the keys scroll it: never zero.
    /// Before the viewer is first drawn - opened while the terminal is too
    /// small - none is known, and End or Page Down went one past the last row,
    /// to an empty page once there was room.
    pub fn viewer_rows(&self) -> usize {
        self.viewer_viewport_height.max(1)
    }
}

/// The UI's helper threads, and how long it waits on them.
pub struct Workers {
    /// Where the detail lines are gathered.
    detail_worker: Latest<(PathBuf, bool, bool), Option<Description>>,
    /// Where the preview is gathered.
    preview_worker: Latest<(PathBuf, bool), Preview>,
    /// Watches mounts for drives coming and going. Dropping it stops it.
    _watch_mounts: Watch,
    /// Given to each watcher as it starts; their reports arrive on
    /// `watch_events`.
    watch_sender: Sender<WatchEvent>,
    watch_events: Receiver<WatchEvent>,
    /// How long the UI waits on a listing before carrying on without it.
    /// Unlimited under test, which needs each answer before checking; likewise
    /// `detail_wait`.
    pub listing_wait: Duration,
    /// How long the UI waits on the detail lines and preview.
    pub detail_wait: Duration,
    /// How often a watcher checks. Shortened under test, so changes are seen
    /// within it.
    pub watch_interval: Duration,
    /// Set while a copy, move or delete runs on its own thread.
    pub job: Option<TransferJob>,
    /// Directories Space is sizing, each on its own thread.
    pub dir_sizing: Vec<DirSizing>,
    /// Directories queued for a free sizing worker, next first.
    pub dir_size_queue: std::collections::VecDeque<PathBuf>,
    /// A branch git is still switching to.
    pub branch_switch: Option<PendingSwitch>,
}

/// Recently typed or chosen values, offered again next time.
pub struct Recall {
    /// The last pattern of + or -, offered again next time.
    pub select_pattern: String,
    /// Find files' last query - name pattern and text - offered again next
    /// time.
    pub find_files_last: FindForm,
    /// Ctrl+R's last replacement, offered again next time.
    pub replace_with: String,
    /// Ctrl+F's last term. Kept when the prompt closes, for F3 and Shift+F3,
    /// and offered again next time.
    pub find_term: String,
    /// Alt+R in the find prompt: the term is a regular expression.
    pub find_regex: bool,
    /// Whether W last left the viewer wrapping, which the next opened file
    /// keeps.
    pub viewer_wrap: bool,
    /// Alt+P's last compression level.
    pub pack_level: crate::fs_ops::PackLevel,
    /// Alt+P's last exclusions.
    pub pack_leave_out: String,
}

impl AppState {
    /// The left panel, or the right.
    pub fn panel(&self, side: Side) -> &Panel {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn panel_mut(&mut self, side: Side) -> &mut Panel {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    pub fn new() -> Self {
        let mut state_left = TableState::default();
        state_left.select(Some(1));
        let mut state_right = TableState::default();
        state_right.select(Some(1));

        let (watch_sender, watch_events) = mpsc::channel();
        let (error, dir_root) = match get_current_dir() {
            Ok(root) => (None, root),
            Err(e) => (Some(e.to_string()), PathBuf::new()),
        };

        Self {
            screen: Screen::Panels,
            dialog: None,
            error,
            // A test starts from the defaults, never from the test machine's
            // config.
            options: if cfg!(test) { Options::default() } else { Options::load() },
            options_cursor: 0,
            help_scroll: 0,
            external_edit: None,
            user_command: None,
            show_preview: false,
            preview: None,
            clipboard: String::new(),
            mounts: Vec::new(),
            active_side: Side::Left,
            left: Panel {
                dir: dir_root.clone(),
                state: state_left,
                children: Vec::new(),
                filter: None,
                flat: None,
                git: PanelGit::default(),
                info: PanelInfo::default(),
                selected: HashSet::new(),
                tabs: Tabs::new(vec![dir_root.clone()], 0),
                listing: None,
                watch: None,
                stale: false,
                disk: None,
                branch: None,
                archive: None,
                space_map: None,
                tree: None,
            },
            right: Panel {
                dir: dir_root.clone(),
                state: state_right,
                children: Vec::new(),
                filter: None,
                flat: None,
                git: PanelGit::default(),
                info: PanelInfo::default(),
                selected: HashSet::new(),
                tabs: Tabs::new(vec![dir_root], 0),
                listing: None,
                watch: None,
                stale: false,
                disk: None,
                branch: None,
                archive: None,
                space_map: None,
                tree: None,
            },
            drawn: Drawn { find_files_page: 10, ..Drawn::default() },
            recall: Recall {
                select_pattern: "*".to_string(),
                find_files_last: FindForm::default(),
                replace_with: String::new(),
                find_term: String::new(),
                find_regex: false,
                viewer_wrap: false,
                pack_level: crate::fs_ops::PackLevel::Normal,
                pack_leave_out: String::new(),
            },
            workers: Workers {
                detail_worker: Latest::new(|(path, is_dir, origin): &(PathBuf, bool, bool)| crate::fs_ops::describe(path, *is_dir, *origin)),
                preview_worker: Latest::new(|(path, is_dir): &(PathBuf, bool)| read_preview(path, *is_dir)),
                _watch_mounts: crate::background::watch_mounts(crate::constants::REFRESH_INTERVAL, watch_sender.clone()),
                watch_sender,
                watch_events,
                listing_wait: if cfg!(test) { Duration::MAX } else { crate::constants::LISTING_WAIT },
                detail_wait: if cfg!(test) { Duration::MAX } else { crate::constants::DETAIL_WAIT },
                watch_interval: crate::constants::REFRESH_INTERVAL,
                job: None,
                dir_sizing: Vec::new(),
                dir_size_queue: std::collections::VecDeque::new(),
                branch_switch: None,
            },
            filter_before: String::new(),
            search_input: String::new(),
            find_shown: false,
            find_note: None,
            impostors: HashMap::new(),
            dir_sizes: HashMap::new(),
            visited: Vec::new(),
            last_click: None,
            bar_drag: None,
            map_drag: false,
            user_at_host: crate::fs_ops::user_at_host(),
            image_cache: ImageCache::default(),
            cursor_detail: None,
            quit_armed: false,
            stay_put: false,
            undo: Vec::new(),
            remote: None,
            pasting: None,
            tapes: if cfg!(test) { crate::options::Mixtapes::default() } else { crate::options::Mixtapes::load() },
            jumps: if cfg!(test) { crate::options::Jumps::default() } else { crate::options::Jumps::load() },
            info_cache: HashMap::new(),
            explosion: None,
            flash: None,
            git_gutter: None,
            last_input: Instant::now(),
            night_drive: None,
            post: None,
            scores: if cfg!(test) { crate::options::Scores::default() } else { crate::options::Scores::load() },
            drive_strips: [Strip::default(), Strip::default()],
        }
    }

    pub fn display_error(&mut self, message: String) {
        self.error = Some(message);
    }

    pub fn reset_error(&mut self) {
        self.error = None;
    }

    /// The open dialog's text field, when one is being typed into: a name, a
    /// pattern, a search term, a text option.
    pub fn dialog_input(&mut self) -> Option<&mut TextInput> {
        match self.dialog.as_mut()? {
            Dialog::Rename(input) | Dialog::Create { input, .. } | Dialog::Transfer { input, .. } | Dialog::Symlink { input, .. } | Dialog::Extract { input, .. } | Dialog::Prompt(_, input) => Some(input),
            Dialog::Pack(form) => form.field_mut(),
            Dialog::Lock(form) => Some(form.field_mut()),
            Dialog::Password(ask) => Some(&mut ask.input),
            Dialog::Revision(list) => Some(&mut list.input),
            Dialog::Options { editing } => editing.as_mut(),
            Dialog::History(list) => Some(&mut list.input),
            Dialog::Palette(view) => Some(&mut view.input),
            Dialog::Mixtapes(list) => list.naming.as_mut().map(|naming| &mut naming.input),
            Dialog::Attributes(form) => form.fields.get_mut(form.focus).map(|field| &mut field.input),
            Dialog::MultiRename(rename) => rename.fields.get_mut(rename.focus),
            Dialog::FindFiles(find) => match find.as_mut() {
                FindFiles::Asking(form) => form.fields.get_mut(form.focus),
                FindFiles::Found(_) => None,
            },
            _ => None,
        }
    }

    /// Whether the open dialog's field is a password, drawn as dots - and
    /// never copied out of.
    pub fn dialog_field_is_secret(&self) -> bool {
        match &self.dialog {
            Some(Dialog::Password(_)) => true,
            Some(Dialog::Pack(form)) => matches!(form.focus, PACK_PASSWORD_ROW | PACK_AGAIN_ROW),
            Some(Dialog::Lock(form)) => form.focus != LOCK_INTO_ROW,
            _ => false,
        }
    }

    /// True while a popup covers the screen. What is behind must stay still: it
    /// is hidden, and the popup answers for it.
    pub fn popup_is_open(&self) -> bool {
        self.error.is_some() || self.workers.job.is_some() || self.explosion.is_some() || self.dialog.as_ref().is_some_and(Dialog::is_popup)
    }

    /// True while a dialog, viewer or editor owns the screen: the popups, plus
    /// the viewer and editor, full-screen modes with their own mouse input, and
    /// the rename field, which sits in the panel, where a click cancels it
    /// instead of being swallowed.
    pub fn is_modal_open(&self) -> bool {
        self.popup_is_open() || !matches!(self.screen, Screen::Panels) || matches!(self.dialog, Some(Dialog::Rename(_)))
    }
}
