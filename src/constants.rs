use std::time::Duration;

// How often to check whether a panel's directory changed on disk.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
// How long the UI waits on a directory read before carrying on without it,
// leaving the panel as it was and saying it is still loading. A responsive disk
// lists even a large directory well within this; only a dead one exceeds it.
pub const LISTING_WAIT: Duration = Duration::from_millis(150);

// Directories sized at once. Alt+Shift+Enter sizes every directory in a panel,
// and a walk each at once would be hundreds of threads fighting for one disk;
// the rest wait.
pub const SIZE_WORKERS: usize = 4;

// Directory sizes kept before those no panel shows are dropped. Each is a path
// and a number, but a long session of Alt+Shift+Enter across a big disk would
// otherwise keep every one.
pub const SIZES_KEPT: usize = 10_000;

// How long a click on a panel's git branch waits for git: for the branch list
// before saying it did not answer, and for a switch before carrying on and
// taking the result later. Git starts and reads refs in a few milliseconds; a
// switch writes the working tree, which takes longer on a large one.
pub const GIT_WAIT: Duration = Duration::from_secs(2);
// The same for the detail lines and preview, which follow the cursor and are
// requested on every key: short enough that holding an arrow key over a dead
// mount still moves, long enough that a live one shows them at once.
pub const DETAIL_WAIT: Duration = Duration::from_millis(30);

pub const TITLE: &str = "File Manager '84";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const ICON_FOLDER: &str = " "; // Added space after icon is workaround for small icons bug in table columns
pub const ICON_FILE: &str = " ";
// Material Design's ghost, nf-md-ghost, for Alt+Shift+G's rows.
pub const ICON_GHOST: &str = "\u{f02a0} ";
// Material Design's incognito mask, nf-md-incognito, for Alt+Shift+I's rows.
pub const ICON_IMPOSTOR: &str = "\u{f05f9} ";
pub const ICON_LOGO: &str = " ";
// Powerline's branch, in Nerd Fonts; one cell wide in every style.
pub const ICON_BRANCH: &str = "\u{e0a0}";

// Drive icons for the mount strip, from the same Nerd Font range.
pub const ICON_DRIVE: &str = "";
pub const ICON_HOME: &str = "";
pub const ICON_REMOVABLE: &str = "";
pub const ICON_NETWORK: &str = "";
pub const ICON_OPTICAL: &str = "";
// A chip for a solid-state disk, a platter for a spinning one.
pub const ICON_SSD: &str = "\u{f035b}";
pub const ICON_HDD: &str = "\u{f02ca}";
pub const ICON_BOOT: &str = "\u{f013}";
pub const ICON_TEMP: &str = "\u{f254}";
pub const ICON_CLOUD: &str = "\u{f0c2}";
pub const ICON_LOCK: &str = "\u{f023}";

// Editor undo steps kept. Each holds only the lines it replaced, so this is
// bounded by the edits, not the file size.
pub const UNDO_LIMIT: usize = 200;

// Directories a tab remembers, for Alt+Left. Browsers keep more, but nobody
// steps back fifty directories by key.
pub const HISTORY_MAX: usize = 50;

// The most files Ctrl+B lists. At the root of a big disk the walk would
// otherwise run for minutes and hold millions of rows.
pub const FLAT_MAX: usize = 100_000;

// Directories Alt+Down lists, across both panels and all tabs. Typing narrows
// it, so more than a screenful is fine.
pub const VISITED_MAX: usize = 200;

// Terminals often reject large OSC 52 payloads, and a megabyte of base64 is not
// worth sending; the internal clipboard still holds it.
pub const OSC52_MAX_BYTES: usize = 64 * 1024;

// A hexdump -C line: offset, sixteen bytes, then the ASCII gutter.
pub const HEX_BYTES_PER_LINE: usize = 16;
pub const HEX_LINE_WIDTH: usize = 78;

// Images are kept downscaled to this many pixels on the longer side - more than
// any terminal's columns, so refitting on resize never needs the original.
pub const IMAGE_MAX_SIDE: u32 = 1024;
// Characters from light to dense, for a light-on-dark terminal.
pub const IMAGE_RAMP: &[u8] = b" .:-=+*#%@";
// Low bits dropped from each colour channel, so neighbouring characters share a
// colour and an escape sequence. Three cuts a full-screen frame from about 170
// KB to 110 KB with no visible banding; four starts to show it.
pub const IMAGE_COLOR_DROP_BITS: u32 = 3;
// How far a filled image may overflow the viewer, in screens each way. An
// extreme aspect ratio would otherwise draw hundreds of thousands of rows -
// slow to build, large to hold, showing nothing the first few screens do not -
// and rebuild them on every resize.
pub const IMAGE_MAX_OVERFLOW: usize = 4;
// Past this the viewer asks before decoding a picture. In pixels, not file
// size: a few hundred KB of PNG can unpack to hundreds of MB. Below the
// decoder's own 512 MB ceiling, so the question comes while it still has an
// answer - beyond that it refuses and the file opens as hex.
pub const IMAGE_MAX_DECODED: u64 = 256 * 1024 * 1024;
// How many times taller than wide a terminal cell is, when the terminal will
// not say. Proportions are kept by drawing half as many rows as columns, so the
// figure must come from somewhere; 2 is an ordinary monospace cell, and what
// fm84 assumed everywhere before it learned to ask.
pub const CELL_ASPECT_FALLBACK: f64 = 2.0;
// The range a reported cell ratio must fall in to be believed. Outside it the
// terminal is reporting something else - a tmux pane gives its whole window's
// pixel size, and some report the window instead of the cell - and drawing to
// it would be worse than the assumption.
pub const CELL_ASPECT_RANGE: std::ops::RangeInclusive<f64> = 1.0..=4.0;
// The sizes + and - step through, as a percentage of Fit or Fill. A fixed list
// instead of a constant factor, so the status bar always shows a round figure.
// It tops out at IMAGE_MAX_OVERFLOW, where the drawing is capped anyway - a
// step past would change nothing.
pub const IMAGE_ZOOM_STEPS: [u16; 8] = [25, 50, 75, 100, 150, 200, 300, 400];
pub const IMAGE_ZOOM_NORMAL: u16 = 100;
// How far a character's colour is shifted from its background when a picture is
// drawn with backgrounds. Enough to read the glyph against its cell without
// washing the colour out.
pub const IMAGE_GLYPH_CONTRAST: f64 = 0.45;

// Bytes copied between progress reports. io::copy over a reader limited to this
// keeps the platform's fast copy path - 2750 MiB/s against 2346 for a
// hand-rolled buffer of the same size - while surfacing often enough to move
// the bar and notice a cancel. On slow media that is an update about every
// 30ms; a larger chunk was no faster and would only coarsen both.
pub const COPY_CHUNK: u64 = 1024 * 1024;
// A transfer finishing within this shows no progress popup. Most copies are
// small, and a popup that flashes up and vanishes reads as a glitch.
pub const TRANSFER_POPUP_DELAY: Duration = Duration::from_millis(150);
// How often a directory being sized reports its running total. A walk finds
// thousands of files a second, and a message per file would be wasted.
pub const SIZE_PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

// Hex digits in a hexdump row's offset, enough for 4 GB.
pub const HEX_OFFSET_DIGITS: usize = 8;
// The largest file F4 edits as bytes, all of it held twice - as it is and as
// saved, to mark what changed.
pub const HEX_EDIT_LIMIT: u64 = 256 * 1024 * 1024;
// How much of a binary file the preview reads for its hexdump: enough to fill
// the tallest pane at the widest row, as nothing there scrolls.
pub const PREVIEW_HEX_BYTES: u64 = 4 * 1024;

// A preview reloads on every cursor move, so it only reads a file's head -
// never the whole file, and never with the large-file prompt.
pub const PREVIEW_MAX_BYTES: u64 = 64 * 1024;
pub const PREVIEW_MAX_LINES: usize = 500;

pub const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
pub const DECIMAL_UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
