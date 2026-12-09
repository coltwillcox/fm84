# ⚡ FM84 - Features

Everything fm84 does, one line each. [USAGE.md](USAGE.md) has each in full, [KEYS.md](KEYS.md) every key, and the [README](../README.md) the short version.

## 🗂️ Navigation
- **Dual panes** with **tabs** in each (Ctrl+T, Ctrl+W, Alt+1…9), swapped with Ctrl+U, synced with Alt+I
- **Go anywhere** - Ctrl+L types a path with Tab completion, Alt+←/→ back and forward, Alt+↓ every directory visited, Ctrl+D bookmarks
- **Command palette** - Ctrl+P lists every action with its key; a few words narrow it, Enter runs the one chosen
- **Alt+J jump** - a few letters of any directory gone to before, in any run, the most used lately first, as zoxide ranks them
- **Drive strip** - each drive its icon and name, cut to fit, down to a letter; click one, or Alt+F1 / Alt+F2. SSD, spinning disk, boot, temp, USB, network, cloud and optical told apart, a lock on encrypted ones, amber on the nearly full
- **Open with** - Shift+Enter or Ctrl+O as the system would, Alt+O to pick a program, your own per extension in `open`
- **Git** - the branch after the path (click it to switch), and M/S/?/!/U marks on each name
- **Git from the panel** - Alt+G stages, unstages, discards or compares with HEAD; **R** opens any branch, tag, stash or commit as a read-only folder
- **user@host** beside the logo, reversed when root

## 🔍 Search and filter
- **Type-ahead search** - start typing, Up/Down between matches
- **Ctrl+S filter** - narrow the panel to a pattern as it is typed
- **Ctrl+B flat view** - every file under the directory in one list; sort by size to find what takes the space
- **Alt+F7 find files** - by name, content or regex, size and age, on a thread of its own; `F` feeds the results to the panel
- **Alt+D duplicates** - files the same as another, fed to the panel with all but one of each selected
- **Alt+R dossier** - the directory summed up: kinds of file, the largest and newest, languages, git activity, copies
- **Alt+Shift+G ghost hunt** - the files nobody has opened in two years, fed to the panel faded with a ghost beside them
- **Alt+Shift+I impostor hunt** - the files whose bytes are not what their names say - the .jpg that is a PDF, the .zip that is a web page, what looks encrypted - fed to the panel masked, the verdict in the detail lines

## 📝 File operations
- **Copy, move, rename, delete** - F5, F6, F2, F8 to the trash, Shift+F8 for good, with progress, cancel, and an ask for names already taken
- **Undo** - Ctrl+Z takes back the last rename, copy, move or move to the trash, refusing what has changed since
- **The directory as text** - Ctrl+E edits the names in the editor: change a line to rename, delete it to delete, duplicate it to copy
- **Mixtapes** - Alt+B gathers files from anywhere onto named tapes kept across runs, Alt+Shift+B lists them and shows one, to copy, move or pack at once
- **The trash as a folder** - Alt+T: look in, copy out, put back where it came from, or empty for good
- **Split and join** - a file too big for a FAT stick split into `.001`, `.002` with a `.sha256`; F5 on the `.001` joins and checks them
- **Room checked first** - a copy that will not fit asks before it writes a byte, not halfway through
- **Verify copies** - an F11 option that reads each copied file back from the disk and checks it, for USB sticks and network mounts
- **Multi-rename** - F2 on a selection, by `[N]`, `[E]`, `[C]` patterns with find, replace and case - and `[Exif:date]`, `[Tag:artist]`, `[Pdf:title]` from inside the files
- **Sort into folders** - a `/` in F2's pattern files the selection into folders made as needed: `[Exif:year]/[Exif:month]/[N].[E]` by date, `[Tag:artist]/[Tag:album]/…` by album
- **Paste as a file** - Ctrl+V writes the clipboard into the panel's directory: a screenshot as a `.png`, text as a `.txt`
- **Links** - Alt+F5 symbolic, Tab in its dialog for hard
- **Attributes** - Alt+A for permissions, owner, group and time
- **Floppy lock** - Alt+L encrypts what is chosen with a password in the age format, safe to share or carry on a stick; on `.age` files it opens them
- **Checksums** - Alt+H for SHA-256, SHA-512 and MD5, or check a `SHA256SUMS`
- **Compare** - Shift+F2 selects what differs between panels, `=` diffs two files side by side
- **Synchronize** - Alt+S plans a two-way sync, row by row, before anything runs
- **User menu** - Alt+M runs commands of your own with `{file}`, `{files}`, `{dir}`
- **Selection** - Space, `+` / `-` by pattern, `*` to invert; Ctrl+C / Alt+C copy paths or names
- **Fields edit as text does** - in a rename, a path or any dialog, Shift+arrows select, Ctrl+A all, Ctrl+X / C / V cut, copy and paste
- **Directory sizes** - Space on one, Alt+Shift+Enter on all, counted in the background as `du` counts
- **Space map** - after Alt+Shift+Enter, a bar behind each row shows what takes the space, as ncdu does
- **Space map screen** - Alt+U draws the directory as neon blocks by size, a treemap to walk with the arrows and Enter

## 📦 Archives
- **Gone into like directories** - zip, 7z and tar in gzip, zstd, xz or bzip2; view, preview, copy out and compare inside them
- **Packages and images** - `.jar`, `.apk`, `.docx` and the other zips by another name, `.deb` packages and `.iso` images, read-only
- **Written into** - F5 and F6 copy and move in, F7 makes, F8 deletes, all of it written whole or not at all
- **Alt+P packs, Alt+F9 extracts** - with a level, one archive for each, patterns to leave out, and a move; safe against paths that would escape
- **Passwords** - zip and 7z packed with AES-256, and asked for when an encrypted one is opened

## 🖥️ Panels
- **Live** - reread when the directory changes on disk; slow or dead mounts never freeze fm84
- **Directory tree** - Alt+F10 turns a panel into its drive's tree, ncd-style, opened and closed with the arrows; Enter sends the other panel there
- **Columns** - Name, Ext, Size, Modified, Attributes; Ctrl+F3…F6 or a click on a heading sorts
- **Brief view** - Alt+F12 shows names alone, in as many columns as fit, as Total Commander's brief view; kept per panel
- **Info column** - filled by your own commands per extension: a picture's size, a song's length, a PDF's pages
- **File colours** - by extension from a `colors` file of your own, with bold, italic and a second colour for light themes
- **Detail lines** - full name, exact size, timestamp, owner, mode and link target under the panels
- **Where a download came from** - an F11 option: the address a file was downloaded from, in the detail lines, from what the browser marked on it or, for Firefox and Zen on Linux, its history
- **Status bar** - selection, disk usage and a clickable F-key bar
- **Any name** - not-UTF-8 names work as themselves, escape sequences in names are drawn harmless

## 🎨 Viewer (F3)
- **Text, hex, and images as coloured ASCII** - PNG, JPEG, GIF, WebP, BMP; fit, fill, zoom, drag, page through a folder
- **Waveforms** - WAV, FLAC, MP3 and Ogg Vorbis drawn as their sound, with the time along the bottom
- **Find, regex, go to line, wrap, selection** - and a prompt before anything huge is loaded
- **Follow** - `F` on a log keeps the view at its end as it grows, as `tail -f`
- **Time machine** - Alt+Left and Alt+Right step the file back and on through the git commits that changed it
- **Git gutter** - a bar beside each line changed against HEAD, Alt+] / Alt+[ from change to change, and who last changed the line in the status bar. In the Editor too
- **Minimap** - the whole text drawn small beside it, matches lit and the view shaded; click or drag to go there. In the Editor and Compare too

## ✍️ Editor (F4)
- **Syntax highlighting**, undo/redo, find and replace with regex, indent and comment lines
- **Safe saves** - written whole, line endings and permissions kept, edits on disk by others caught
- **Hex editing** - a binary opens as its bytes, to overwrite in hex or as characters, with undo and go to offset

## 👁️ Preview (F12)
- **The other panel shows the file under the cursor** - text, hexdump or directory count, never more than 64 KiB read

## 📡 Phone and network
- **Share with a phone** - Alt+Q serves what is chosen as a QR code to scan; several files or a directory go as one zip
- **Receive from a phone** - Alt+Shift+Q: a page on the phone sends files into the panel, each whole or not at all
- **Clipboard with a phone** - Alt+V: text from the phone onto the clipboard or into a note, and the computer's clipboard back to the phone
- **Remote** - Alt+W: the phone drives fm84 on a TV across the room - the listing to tap, a pad of keys, the viewer paged
- **Null modem** - Alt+N sends files to another fm84 on the network, found by itself; Alt+Shift+N listens, asking before it takes anything

## ⚙️ Options (F11)
- **18 themes**, light ones included, and 23 languages built in
- **Columns, sorting, date and size formats, icons, square or rounded corners, the outer frame or none, cursor, terminal, external editor, confirmations** - saved to `~/.config/fm84/config` as plain `key = value`
- **For fun** - an Outrun progress bar, rows that burst when deleted for good, Turbo neon with scanlines, animation - a sliding cursor, rows booting up, popups wiping open - a glow around the panel in use, a drive light that flickers while a job runs, a BIOS-style POST screen at the start, a night drive when left alone, and arcade high scores in F1
