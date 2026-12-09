# 📼 Changelog

All notable changes to FM84 will be documented in this file.

*The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).*

---

## [0.60.0] - 2026-12-09

### ✨ Added
- 🎭 **Impostor hunt** - **Alt+Shift+I** reads the first 64 KiB of the files under the panel's directory, or of what is selected, and finds those whose bytes are not what their names say: a `.jpg` that is a PDF, a `.zip` that is a web page a server sent in place of the file, a `.txt` that is gzip, a `.png` with no PNG signature in it. About thirty formats are known by their signatures, every zip by another name counting as a zip. Bytes as random as encrypted ones where a picture or text is promised are called out too, and so is `photo.jpg.locked`, a name added after a known one over such bytes, as ransomware leaves them; `.gpg`, `.age` and `.kdbx` are encrypted on purpose and left alone. Fed to the panel as Find files feeds it, the most alarming first, each with an amber mask beside it, `?` with plain icons, and the detail lines saying what it really is - `PDF inside, named .jpg`. A format that may start any way is accused only when another's signature is found inside, and a short signature found by chance never accuses anything. Nothing is selected; refused inside an archive

### 🛠️ Changed
- 📚 **The README split up** - the README keeps the screenshots, the highlights, the everyday keys and how to install; the full feature list moved to `doc/FEATURES.md`, installing, the command line and `cd84` to `doc/INSTALL.md`, and the palette to `doc/ABOUT.md`. The README's Documentation section lists them all, and says where the man page is in a release archive
- 🧹 **Fewer icons in the documents** - headings keep theirs; the lines under them go without

## [0.59.0] - 2026-12-02

### ✨ Added
- 💿 **Drives named in the strip** - each drive its icon and its name, `/`, `~`, `boot`, `grimlock`, so the one wanted is seen without going through them. Where they do not all fit, every name is cut to one length - down to its first letter, as a drive letter - with the drive in use named in full after them; only where even letters do not fit are they icons alone, as before. Two mounts of one name take their parent's before it, `mnt/data` and `media/data`
- 🔍 **Drives told apart** - on Linux, a solid-state disk is a chip and a spinning one a platter, by the kernel's flag for the disks under it, through partitions, LVM and dm-crypt alike; `/boot` and `/efi` are a gear, `/tmp` and `/var/tmp` an hourglass, and an rclone, gcsfuse, s3fs or onedriver mount a cloud, apart from network shares. With plain icons, the letters `S`, `H`, `B`, `T` and `C`. An encrypted drive has a lock after its name, `*` with plain icons, and one nine tenths full or more its icon in amber - network, cloud and optical drives are never asked, so a dead one holds nothing up
- 🌐 **NFS and SMB shares in the strip** - `nfs`, `nfs4`, `cifs`, `smb3` and `smbfs` mounts are offered as network drives; only fuse ones were before

### 🐛 Fixed
- ☁️ **The POST screen and a cloud drive** - the start's POST screen asked a cloud drive its size, which one not answering would hold up; it is passed over, as a network share is

## [0.58.0] - 2026-12-02

### ✨ Added
- 🌐 **Where a download came from** - an F11 option, **Where a download came from**, under Panels and off to start with, that says in the detail lines the address a file was downloaded from: `from https://example.com/paper.pdf`, cut at its end so the site stays. A blob: or data: address, which lived only in a browser's tab, gives way to the page it was taken from. On Linux from `user.xdg.origin.url`, as Chromium and its kin, `wget --xattr` and `curl --xattr` keep it; on macOS from Finder's *Where from*, which Safari, Chrome and Firefox write; on Windows from the `Zone.Identifier` every browser writes beside a download. Firefox and its kin - Zen, LibreWolf, Floorp, Waterfox - write nothing on Linux, so their history is asked instead, as installed, as a Flatpak or a Snap: copied with its log, since the browser holds it locked and its newest downloads wait in the log, read by `sqlite3` in a directory only you can enter, and removed. Read again only when a history changes, and no sooner than five seconds after; without `sqlite3`, not at all. A link's target is shown over it, and everything is read on the detail lines' own thread, so a slow history holds nothing up

## [0.57.0] - 2026-11-30

### ✨ Added
- 📰 **Brief view** - **Alt+F12** shows the panel as Total Commander's brief view: each entry its icon and name alone, down a column and on into the next, three or four times as many on screen. Columns are as wide as nine names in ten need, so one long name does not take a column of its own - at least two where the panel has room, up to eight - and a name too long for its column keeps its start and its end around `…`, where names in one directory differ. **←**/**→** go a column across, **PageUp**/**PageDown** every column shown, and it scrolls a column at a time, only as far as brings the cursor's into view; a click lands on the entry under it, in any column. Colours, the selection, git marks, F2 typed over the name, the space map's bars inside each cell and F11's Animation - the cursor sliding across and down, entries appearing down the columns, a copy's new ones glowing - all as in the full view. **Alt+F12** again for the columns; each panel keeps its own, for the next run too
- 📂 **Sort into folders** - a `/` in F2's pattern sorts what is chosen into folders below its directory, made as they are needed: `[Exif:year]/[Exif:month]/[N].[E]` files a camera's photos by date, `[Tag:artist]/[Tag:album]/[Tag:track] [Tag:title].[E]` an album, `[E]/[N].[E]` everything by its kind; on Windows `\` does as well. Only the pattern makes folders - a `/` in a tag becomes `-`. A folder already there, or a link to one, is gone into; the table marks a name whose folder would have to be where a file is or another new name is. **Ctrl+Z** puts everything back and takes away the folders made, while nothing else is in them
- 📅 **`[Exif:year]` and `[Exif:month]`** - the year and month a photograph was taken, on their own, for F2's pattern
- 📥 **Paste as a file** - **Ctrl+V** in a panel writes what is on the clipboard as a new file in its directory: a picture - a screenshot, an image copied in a browser - as itself, `pasted 2026-11-30 14-05-12.png`, its ending from what its bytes are; otherwise the text, as `.txt`, or what was last copied in fm84 where the system's clipboard cannot be read. Never over anything, the cursor landing on it, and **Ctrl+Z** takes it back. Pictures are read by `wl-paste` on Wayland, `xclip` on X11 and `osascript` on macOS; Windows pastes text only. On a thread of its own, so a clipboard that does not answer holds nothing up
- ✂️ **Fields edit as text does** - the rename field, a path, a pattern, Find and every dialog's text: **Shift** with the arrows, **Home** or **End** selects, **Ctrl+A** all of it, and typing or a paste replaces what is selected. **Ctrl+C** and **Ctrl+X** copy and cut, to fm84's clipboard and the terminal's; **Ctrl+V** pastes the system clipboard. A password is pasted into, never copied out of. A paste into the command palette or a list's filter narrows it, as typing does

### 🐛 Fixed
- 🐌 **A long paste into a field** - the terminal's paste into a field went in a character at a time, each found from the start: 64 KiB took seconds, and a large one froze fm84 for minutes. It goes in at once
- 🔤 **Keep both with a name not in UTF-8** - a copy kept beside one of the same name, or a file from a phone or another fm84 numbered past one, was named with replacement characters in place of the name's own bytes; it keeps them
- 📥 **A name taken while a file came in** - a file from a phone, a phone's note or a file from another fm84 whose name was taken the moment it was to go in was meant to go beside it as `name (2)`, but was lost instead; it goes beside it

## [0.56.1] - 2026-11-28

### 🛠️ Changed
- ⚡ **Faster text search** - a line or a piece of a file that cannot hold the term is passed over at once, before the term is looked for in it character by character: plain text in Find files' Containing goes about a hundred times faster, and Ctrl+F in a long text, and the matches lit in the viewer, editor and minimap, many times faster too. What is found is the same
- 📋 **Faster paste in the editor** - pasting many lines into a highlighted file makes room for them in one go, not a line at a time, which took longer the longer both were
- 🔤 **Faster sorting** - ignoring case, each name is lowered once for the sort, not at every comparison: a long listing, Ctrl+B's flat one above all, sorts in less than half the time

## [0.56.0] - 2026-11-28

### ✨ Added
- 🔢 **Hex editing** - **F4** on a binary opens its bytes as a `hexdump -C`, to change in place: two hex digits make a byte and move on, **Tab** goes over to the characters to type them instead, and what has changed since the file was read or saved is lit. Only ever overwritten - nothing is put in or taken out, so every offset stays where it was. **Ctrl+G** goes to an offset, in decimal or as `0x1f` or `1fh`; **Ctrl+Z** and **Ctrl+Y** undo and redo a byte at a time; a click picks the byte under it. Saved as the editor saves, written whole beside the file and swapped in, asking first when something else changed it meanwhile. Sixteen bytes to a row, or eight or four on a narrow screen. Up to 256 MiB
- 🔊 **Waveform** - **F3** on a WAV, FLAC, MP3 or Ogg Vorbis file draws its sound across the viewer, from the quietest to the loudest of each stretch, the loud part lit and silence a line through the middle, with the time along the bottom; the status bar says the format, rate, channels and length. Decoded on a thread of its own, so a long one opens at once and its waveform comes when ready; Esc stops it. **X** goes on to its bytes as text and hex, as for a picture. The decoders are pure Rust - claxon, nanomp3 and lewton

### 🛠️ Changed
- 🔤 **A text file with a stray byte** - F4 on one with a byte that is not UTF-8 refused it; it opens as bytes, to put right without touching the rest

## [0.55.1] - 2026-11-28

### 🐛 Fixed
- 🔑 **A wrong password in Alt+L** - opening `.age` files with the wrong password asked to Retry the same one, which could never work; those files are set aside and, once the rest are done, the dialog opens again on them alone, saying **Wrong password**, for another
- 🔤 **Names not in UTF-8** - a name whose bytes are not UTF-8 is kept as it is where it was changed or lost: the other panel's directory as the place Alt+L locks into, Alt+P packs into and archives extract into; a locked file opened again; the archive Alt+P names after what goes in; one file's checksum file; the pieces of a split file joined; and a path typed in Ctrl+L or a destination field, gone to or completed, under such a directory

## [0.55.0] - 2026-11-28

### ✨ Added
- 🔒 **Floppy lock** - **Alt+L** encrypts what is chosen with a password, in the age format - the files `age -p` and rage make, so either opens fm84's and fm84 opens theirs. A file becomes `name.age`, a directory `name.tar.age`, a tar of itself, in the other panel's directory or wherever the dialog is told; the password is typed twice. On `.age` files alone it opens them instead, `.age` taken off the name, a directory's coming out as the `.tar` it went in as, for Enter to go into. A job with the bar and Esc, each file written beside where it goes and put there once whole; a wrong password, or a file locked to a key, is asked about and can be skipped, with nothing written; a name already there goes by **When destination exists**; Ctrl+Z takes back what was made. What was locked stays where it was
- 🎛️ **Command palette** - **Ctrl+P** lists every action of the panels with its key, as F1 says it, in the language shown. Words typed narrow it, in any order and any case unless one has a capital; **Enter** presses the key of the one chosen, so it does just what the key does. **Ctrl+Shift+P** as well, where the terminal passes it on - kitty, WezTerm and Windows Terminal keep it for themselves
- 💾 **POST screen** - an F11 option, **POST screen at the start**: fm84 starts as a PC of '84 did, the memory counted up to what the machine has, then "Detecting drives..." listing the mounts one by one with their sizes - none asked of a network mount, which could hold the start up - and then the panels, in about three seconds. Any key or click skips it; **Del** goes to F11, as SETUP. Off by default

### 🛠️ Changed
- 📦 **Dependencies brought up to date** - ratatui 0.30, sevenz-rust2 0.27 and lzma-rust2 0.26 among them, with no change to how anything looks or works

### 🐛 Fixed
- ⌨️ **Shift's name in four languages** - German, Spanish, French and Italian write Shift as their keyboards print it, Umschalt, Mayús, Maj and Maiusc, and three of their keys said it in English: Alt+Shift+G, Alt+Shift+N's hint and Alt+Shift+B
- 💬 **Lock's job in five languages** - what is said when a lock cannot be made, or while it is, follows how each says it of a copy, in German, French, Croatian, Slovenian and Dutch

## [0.54.0] - 2026-11-27

### ✨ Added
- 💡 **Drive light** - an F11 option, **Drive light while a job runs**: a light before the clock in the top bar, as a floppy drive's - dark with nothing running, flickering green while a job reads or writes, steady green while it runs with nothing moving, and amber while it waits on a question. Off by default
- 📱 **The phone in the README** - four screenshots of the pages a phone sees: the remote, the clipboard both ways, and files sent into fm84

## [0.53.1] - 2026-11-27

### 🛠️ Changed
- 🎮 **The remote's page keys named** - Alt+W's pad said `⇤` `⇥` `⇞` `⇟`, which few could read, and `⇥` is Tab's sign on many keyboards; they say **Home**, **End**, **PgUp** and **PgDn**, as the language's keyboards print them - Pos1 and Bild↑ in German, Début and PgPréc in French
- 🖱️ **A click on Remote** - the mark beside the clock, while a phone is fm84's remote, shows the remote's code as Alt+W does: to stop it, or for another phone

## [0.53.0] - 2026-11-27

### ✨ Added
- 📱 **Share with a phone** - **Alt+Q** serves what is chosen on the network for a phone to download, the address drawn as a QR code to scan: a file as it is, several or a directory as one zip, written as it goes out. On a port the system gives and a path made up for it, which nobody can guess; it goes on answering until Esc, as a phone's browser asks once to see what a file is and again to save it. **Tab** shows the code for another of the machine's addresses, its own network first
- 📥 **Receive from a phone** - **Alt+Shift+Q** shows a code for a page, in fm84's language and its theme's colours, drawn in pixels: the files chosen on it go into the active panel's directory, each with a bar, a few at a time. Each is written beside where it goes and put there once it is whole, so one given up on halfway leaves nothing; a name taken is kept and the new one goes beside it as `name (2).ext`; a path in a name cannot leave the directory, and one the drive has no room for is refused first. **Ctrl+Z** after Esc takes back what came
- 📋 **Clipboard with a phone** - **Alt+V** shows a code for a page with a text box: **To fm84's clipboard** puts its text on fm84's clipboard and the terminal's, **Save as a file** writes it as `note.txt` in the panel's directory, never over one, and **Get fm84's clipboard** brings the system's clipboard to the phone - read by `wl-paste`, `xclip`, `xsel`, `pbpaste` or `Get-Clipboard`, and where none of them can, what was last copied in fm84. Text only, up to 1 MiB
- 🎮 **Remote** - **Alt+W** makes a phone fm84's remote, for a terminal on a TV: its page shows the active panel's entries around the cursor, a tap puts the cursor on one and a tap on it opens it, and a pad sends the arrows, PageUp and PageDown, Home and End, Enter, Backspace, Tab, Esc and F3 as keys typed - those and no others, so nothing is deleted, renamed or quit from the phone. It says which file the Viewer or the Editor has open, and when a question or a job on the screen is taking the keys. The code goes once a phone finds it, the remote going on with **Remote** by the clock, until **S** in Alt+W's popup
- 🔌 **Null modem** - files sent from one fm84 to another on the same network, panel to panel. **Alt+Shift+N** listens, taking files into the active panel's directory, found only while its popup is open; **Alt+N** lists the fm84s listening, found by broadcast on UDP port 18484, and **Enter** sends what is chosen to one as a job, with the bar and Esc. A name taken over there is asked about here, with the size and date of the file in the way, as **When destination exists** says. Each file is put in place once whole, dates and permissions kept; a path that would climb out is refused; links are left out; Ctrl+Z after Esc takes back what came. The receiving end is asked first who wants to send, how many files and how big - an F11 option, **Null modem asks first**, on by default
- 🖼️ **Outer frame** - an F11 option: off, the line around the whole screen goes, its edges left blank, while the title, the clock and the F-keys written on it stay and the lines inside run out to the side. Popups keep their frames. On by default

### 🐛 Fixed
- 📅 **A file dated past what a calendar holds** - one dated before the year 1 or after 9999, which tmpfs will keep, ended fm84 as the panel came to its date; such a date is shown as `?`
- 🧭 **`..` past the root in Ctrl+L** - `/a/../../b` went to `/../b` rather than `/b`, and a relative path lost the steps it took above where it started; past the root there is nowhere further up, and a relative path keeps each step up
- 🔐 **The mark of an encrypted entry** - an encrypted entry of an archive was marked `encrypted` in English whatever the language; it is in the language shown

## [0.52.0] - 2026-11-12

### ✨ Added
- 🌿 **A git gutter** - in the viewer and the editor, beside the line numbers, what has changed against what the last commit has of the file: a bar on each line added or changed, coloured as the panels' git marks are, and a line on the edge of one where lines were taken away - a column of its own with the line numbers off. **Alt+]** and **Alt+[** go to the next run of changes and the one before, or **Alt+Down** and **Alt+Up**, as most terminals send Alt+[ as the start of another key. The status bar says who last changed the cursor's line - the top line in the viewer - how long ago and the commit's subject, or that it is not committed yet. The editor marks each edit as it is made. HEAD's version and who changed what are read on a thread as the file opens, and again when a commit moves HEAD; a file opened through a link is compared as the file it leads to. Not on a picture, a hexdump or an older version from Alt+Left. An F11 option, **Git changes beside the line numbers**, on by default

### 🐛 Fixed
- 🌿 **Alt+G on a file named like a pattern** - git read a name as a pattern, so staging a file called `*` staged every file beside it, and discarding its changes threw away those of the whole directory. A name is the file of that name, for the time machine too
- 👯 **Alt+D on a file reached twice** - chosen in what Find found, and inside a directory chosen beside it, a file was found to be a copy of itself, and one of the two chosen for deleting: the only copy there was. A file met again, by any way, is not counted again
- 🕐 **Alt+A's modified time** - was set by opening the file, so a file its owner may not read was refused, a named pipe waited for good for something to write to it, and on Windows the time was not set at all. It is set by the name, as `touch` sets it
- 📂 **Overwrite all older** - replaced a file whose time only a filesystem's rounding had made older - FAT keeps times to two seconds, NTFS to a tenth of a microsecond - so a copy made there before was made again every time. Older is by more than two seconds, as Shift+F2 and Alt+S have it
- 🔎 **Typing in a flat view** - Ctrl+B's files, and Find's, are named by their path below the directory, and a name typed found only those at the top; the file's own name finds it, wherever it is
- ⌨️ **Keys cut off in popups** - on an 80-column terminal, or in a language that says more, the keys under a popup ran off its right edge: Alt+J lost Enter and Esc, the bookmarks Remove, F11 Esc - Close. They are broken onto as many rows as they need, between one key and the next, the list leaving them room
- 📖 **F1's long lines** - were cut off at the right on an 80-column terminal, and in several languages on any; they are broken onto another row, and F1 scrolls by the rows it has

## [0.51.0] - 2026-11-12

### ✨ Added
- 🗺️ **A minimap** - beside the viewer's, the editor's and Compare's text, when there is more than fits: the whole of it drawn small in half blocks, each half a cell a run of rows, brighter as its rows are fuller. The rows on screen are shaded behind it and the matches of a search lit; in Compare, the left file runs down its left half and the right down its right, what differs lit. A click puts the rows there in the middle of the view, the top and bottom cells going to the very start and end, and a drag follows the pointer; in the editor the cursor stays where it is. F11's **Minimap width** has it 2 or 4 columns wide - each column the next 40 or 20 characters of a line - or off. 2 by default
- 🎞️ **Animation** - an F11 option: the cursor slides to its row rather than jumping there; a directory's rows come up one after another as a CRT warms, a beam along the newest, the first time a panel comes to it; every popup wipes open from its middle; and the rows a copy, a move or a join made glow a moment in the title's colour. Each is over in a fraction of a second, drawn at about 60 frames a second only while something moves. Off by default
- ✨ **Glow around the active panel** - an F11 option: the lines around the panel in use drawn brighter, in the title's colour, and the other panel dimmed a shade - files in colours of the terminal's own, named or numbered in the `colors` file, as well. Not a preview in the other's place. Off by default
- 📜 **Paging through F11** - **PageUp** and **PageDown** a page at a time, **Home** and **End** to the first option and the last

### 🐛 Fixed
- 📜 **F11's list on a short screen** - from the last option, Up moved the whole list and kept the cursor at the bottom of it; the cursor moves through what is on show, and the list only once it goes past the top or the bottom, a group's heading coming in with its first row
- ✂️ **Splitting beside a file of the same name** - a split into two pieces deleted a `name.003` already there, and any after it, though nothing was written over and nobody asked; what follows the last piece is taken away only when an earlier split is written over, as it was meant to be
- 💥 **A job's thread that failed** - put the terminal back and printed its report over the screen while fm84 went on, on a terminal it could no longer draw on or read keys from. Only a failure of fm84 itself does that now; a job's says it stopped unexpectedly, as before, and its report is printed once fm84 quits
- 🧹 **What was copied out of archives** - to be viewed or opened, it was cleaned away only on quitting normally; after an error or a crash it was left in the temporary directory for good, decrypted where the archive had a password. It goes however fm84 ends
- ✍️ **Backspace after Shift+Down on the last line** - Shift+Down there goes nowhere and selects nothing, but left a selection's start behind it; Backspace joining the line to the one above then cut a selection out of lines no longer there, and could crash the editor. Nothing selected is let go of at the first edit
- 📏 **End or Page Down in a viewer not drawn yet** - opened while the terminal was too small to draw it, End and Page Down went a row past the end, to a page of nothing once there was room; they stop on the last row
- 🔢 **Down after End in a popup's list** - in the checksums, Ctrl+E's plan and Alt+R's dossier, End goes as far as it can and the next drawing brings it back; with no drawing between, while the terminal was too small, Down went past the largest number there is, and round to the top in a release build. It stays at the end
- 🧱 **The space map's arrows while too small to draw** - chose among the blocks last drawn, which could be another directory's, and put the panel's cursor on an entry that was not there; one past the panel's entries is passed over

## [0.50.0] - 2026-11-11

### ✨ Added
- 🦘 **Jump to a directory** - **Alt+J** lists every directory the panels have gone to, in this run and the ones before, the one used most and most lately first, as zoxide ranks them: a visit counts four times within the hour, twice within the day, half within the week and a quarter after. Typing narrows it - each word in the path in the order typed, the last in the directory's own name, so `pro fm` is `~/programs/fm84`; lower case matches either case. **Enter** goes. Where the panel is already is left out, and what is inside an archive, a git commit or the trash is never kept; one gone since is said to be, and forgotten. Kept in a `jumps` file beside the config, written as fm84 quits onto what another fm84 left there meanwhile
- 🧱 **The space map as a screen** - **Alt+U** draws the panel's entries as blocks as big as the room each takes, the largest near square, outlined in its own colour with its name and size inside where they fit. Directories are counted as Alt+Shift+Enter counts them, the blocks growing as they are; what is too small for a block of its own shares one, as `+37`. The arrows go from block to block, **Enter** goes into a directory and maps it in its turn - or on a file, back to the panel with the cursor on it - **Backspace** goes up, **Esc** back to the panel on the block chosen. A click chooses a block, and one on the block chosen goes in
- 📁 **Directory brackets** - an F11 option: off, a directory is drawn as `src` rather than `[src]`. On by default
- ⬜ **Corners** - an F11 option: square or rounded, on every box fm84 draws. Square by default

### 🐛 Fixed
- 🎨 **File colours in a flat view** - Ctrl+B's and Find's files are named by their path, so a whole name in the `colors` file, as `makefile`, never matched there; a file is coloured by its own name
- 🕰️ **A picture from a file's git history** - Alt+Left decoded an old version of a picture whatever it would unpack to; past what opening one asks about, it is shown as the binary it is. And one shown so no longer kept every step after it in hex: the view goes back to the picture as soon as there is one to draw
- 📏 **A large file from a file's git history** - an old version was read whole, past F11's size limit on opening files; git is asked its size first, and one too large is refused, saying so
- 🏷️ **Brackets of a name's own in multi-rename** - `[[C]] [N]` came out as written rather than `[3] a`; the token inside is read, the bracket around it kept
- ✍️ **F4 on a picture** - decoded the whole of it, and read the next one ahead, only to say it is binary; it says so without reading the file
- 🔠 **Names alike but for case** - `README` and `readme`, with case ignored, came in whatever order the directory gave, which can change from one reading to the next; they are put in order by the names themselves, in the panels and the tree, as Find already did
- 🇷🇴 **Romanian counts** - those ending in 01 to 19, as 101, took the form with "de"; they take the form without it, as 2 to 19 do
- 🧑‍🔧 **Alt+G on several files** - stopped at the first that failed, leaving the rest not staged, unstaged or discarded; every one is tried, and the first failure said
- ⚖️ **Comparing with HEAD** - read HEAD's version whole before any limit; git is asked its size first, and one past F11's limit is refused
- 🧰 **Alt+O's applications** - one whose program had been uninstalled, its desktop entry left behind, was still offered; one whose `TryExec` is not there is left out

## [0.49.3] - 2026-11-11

### 🐛 Fixed
- 🪟 **Warnings in the Windows build** - three: an owner lookup re-exported to nothing, the owner and group fields of Alt+A that Windows never shows, and the hard links a directory size walk keeps, which only Unix reads. Each is now built only where it is used; nothing works differently

## [0.49.2] - 2026-11-11

### 🛠️ Changed
- 🏷️ **The README's version** - said 0.48.0 through 0.49.1; it says the version it comes with

## [0.49.1] - 2026-11-11

### 🐛 Fixed
- 🪟 **The Windows build** - did not compile since 0.48.0, the trash folder asking for an error only the Linux and BSD trash has. the release stopped there, so 0.48.0 and 0.49.0 were never published, on any platform or crates.io; this release brings both
- 🗑️ **A trash failure on Windows** - reads as the system says it, as "Access is denied.", not as the raw code the trash library gave

## [0.49.0] - 2026-11-11

### ✨ Added
- 🕰️ **A file's git history in the viewer** - **Alt+Left** in F3 shows the file as the last commit that changed it had it, again for the one before, and on back; **Alt+Right** comes forward, and past the newest is the file as it is. Renames are followed, merges passed over. Where the view was stays, as far as the other version goes, and wrap, hex, fit and zoom with it; the status bar says which commit of how many, how long ago and its subject. Follow waits for the file as it is
- 📦 **More archives gone into** - zips by other names - `.jar`, `.war`, `.apk`, `.aab`, `.xpi`, `.whl`, `.epub`, `.cbz`, `.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp` - a `.deb`, its `control.tar` and `data.tar` each a folder, and an `.iso` image, with Rock Ridge and Joliet names, links and modes. All read-only: gone into, viewed, copied out and extracted as any archive, never written into
- 🎨 **File colours of your own** - a `colors` file beside the config gives files a colour by extension, a line each as `rs toml = #dea584`: `#rrggbb`, `#rgb`, 0 to 255 or a name as `bright-red`, with `bold`, `italic`, `underline` or `dim`, or one alone to keep the colour fm84 picks. `md = #7aa2f7 / #1a4b95` is one for dark themes and one for light ones. Two-part endings as `tar.gz` and whole names as `makefile` work; `*` is every file. The first line for a file wins, and one with none keeps its colour as before. **E** on F11's Theme row edits it, made with examples the first time; a change shows within a second of saving
- ┃ **Full-height column lines** - an F11 option: the lines between the columns run through the heading and down to the bottom of the panel, not only beside the entries. Off by default

### 🐛 Fixed
- 🧮 **An Info column command left running** - what one started in the background, or a pipeline whose end had gone, held a thread for good. It is stopped with the command
- 📡 **A log followed for hours** - was held whole; past what was open when Follow began, it is let go of from the top, as a terminal's scrollback is
- 🔭 **Find files from `/`** - kept every path it found; it stops at as many as a panel lists, which is all F could feed it, and says so
- 📏 **Directory sizes** - every one Alt+Shift+Enter ever counted was kept; past a limit, only those of what the panels show are
- 🖼️ **A picture opened while it was read ahead** - was decoded a second time beside it, two of it at full size at once. It is waited for
- 💬 **Ctrl+/ with the cursor in the indent** - moved the cursor past the comment mark; it stays where it was
- 🎞️ **An MP4 with a made-up atom size** - could set the tag reader going round for good
- 🏷️ **Git marks after a rename in the work tree** - for a file moved and added with `-N`, where it came from was read as an entry of its own, and could mark the wrong one
- 🛡️ **A git commit made by hand** - holding a tree named `..` listed what was in it as `../x`, which copying out would have written outside the target. It is refused, as in any archive

## [0.48.0] - 2026-11-10

### ✨ Added
- 🌳 **Directory tree** - **Alt+F10**, as Norton Commander had it, turns a panel into the tree of its drive's directories, ncd-style, opened down to where the panel is. **→** and **+** open a directory, or go into one open already; **←** and **-** close it, or go up to the one it is in; **Enter** sends the other panel there and the tree stays; **Esc** or Alt+F10 again lists files again, in the directory under the cursor. Typing jumps to a name on show, ↑ ↓ to the next; **`*`** opens everything below, as a job - links to directories not gone through, other filesystems left alone, at most 5000. **F5** and **F6** copy and move the directory to the other panel, **F7** makes one inside it, **F8** deletes it; never the top. A click puts the cursor on a row, on its mark opens or closes it, and twice is Enter. Directories are read the first time they are opened, on a thread: a mount that does not answer shows `…` and holds nothing up. Inside an archive, a git commit or the trash, the tree is of that
- 🗑️ **The trash as a folder** - **Alt+T** opens the system's trash in the panel, as an archive or a git commit is gone into: everything in it by the name it had, two of one name told apart, dated when it went. **F3** views, **F5** copies out, and a directory in it can be gone into; **F6**, or **Enter** on a file, puts back where it came from, asked about when the place is taken; **F8** empties for good, asked first. Only the whole of what went is put back or emptied. The panel follows the trash as it changes. On macOS, with Full Disk Access for the terminal, it is looked into, copied out of and emptied, but not put back - macOS does not say where things came from. Alt+T again goes back
- 👻 **Ghost hunt** - **Alt+Shift+G** feeds the panel the files nobody has read or written in two years, oldest first, drawn faded with a ghost beside them - a clean-up list, nothing chosen. Not on a filesystem mounted `noatime`, where every file would look as old as it was made
- ✂️ **Split and join** - a file too big for where it goes - past 4 GiB onto a FAT drive, told on Linux, macOS, the BSDs and Windows - is asked about before a copy or move writes anything: **P** splits it into `name.001`, `name.002` and on, with `name.sha256` beside them that `sha256sum -c` reads; **S** skips it. **F5** on the `.001` joins them back into the whole file, each piece checked against the `.sha256` as it goes through, and a piece that does not match leaves nothing
- 📼 **Mixtapes** - the basket is now baskets with names, kept across runs: **Alt+B** adds to the tape playing; **Alt+Shift+B** lists the tapes - "Release files", "Tax 2026" - with **Enter** or **1**…**9** to show one in the panel, all of it chosen for F5, F6 or Alt+P, **Space** to play one, **N** a new one, **R** to rename, **D** to remove one, never its files. They follow renames and moves, every tape
- 🌃 **Night drive** - an F11 option: left alone on the panels for 1, 3, 5, 10, 15 or 30 minutes, fm84 drives down the Outrun grid, palms going by, the sun on the horizon and the logo over it, drawn as Turbo draws when it is on. Any key or the mouse, and the panels are back as they were - that key doing nothing else. Off by default

### 🛠️ Changed
- 🧺 **The basket lasts** - what Alt+B gathers is kept in the `mixtapes` file beside the config, not lost when fm84 quits
- ⌨️ **Alt+F10** - is the tree, not a quit; F10 and Shift+F10 quit as before

## [0.47.0] - 2026-11-10

### ✨ Added
- ✍️ **Archives written into** - **F5** and **F6** copy and move into a `.zip`, `.7z` or tar the other panel is in, or a path typed through one; **F7** and **Shift+F4** make a directory or an empty file inside one, landed on; **F8** and **Delete** delete from one, always asked first, as there is no trash to go to. A name already there is asked about as a copy asks, and two directories are merged. The archive is written again beside itself and put in its place whole, so a cancel or a failure leaves it as it was; what stays is carried across as it is - a zip's entries still compressed, or encrypted, a tar's headers byte for byte, owners, hard links and all. A move takes off the disk only what went in. Renaming, editing, links and attributes inside one are still refused, and a git commit stays read-only
- 🎚️ **Pack with options** - Alt+P's dialog has more under the name, gone through with **↑** **↓** and changed with **Space** or **←** **→**: how hard to pack, Fast, Normal or Best, kept for next time; **One archive for each**, named after it, the name becoming `*.zip`; **Then delete what went in**, for good, once the archive is there and only what is as it was packed; **Leave out**, patterns as `tar --exclude` takes them - `.git;*.o;target/`, a path as `src/*.rs` found anywhere - kept for next time; and a **Password**, typed twice
- 🔐 **Passwords** - a `.zip` or a `.7z` packed with one is encrypted with AES-256, a 7z's names with it. An encrypted archive asks for its password as it is gone into, copied out of, extracted or written into, and again when the one given is wrong; given, it is kept while fm84 runs, never on disk. Written into, an encrypted archive takes what comes in under the same password, and a wrong one writes nothing
- 🗜️ **`.tar.zst` made** - packed and written into as the other tars are
- 👯 **Two of one name** - packing or copying into an archive from the basket or Find files, two entries of one name are asked about as a copy asks: one in place of the other, left out, or beside it, numbered

### 🛠️ Changed
- 🕹️ **F1's high scores** - before About, not after it

### 🐛 Fixed
- 🧾 **A quoted placeholder** - in the user menu, Open with and the Info column, a placeholder quoted as a shell user quotes a name - `"{file}"`, `'{name}'` - came out of the quotes: a name with spaces came apart and a `*` in one was spread over the directory. It is one word however it is quoted
- 🔐 **`=` in Alt+A's mode** - `a=rx` kept the sticky bit, and `u=rwx` took away a directory's setgid bit, which gives what is made in it its group. Both now go as `chmod` has them
- ↩️ **Undoing a move** - a directory moved and then written into, or a file moved and then edited, could not be moved back. Being the same entry is enough: nothing is lost by putting it back
- 🧰 **Open with** - a field code no longer used, as `%m`, reached the program as an empty word it took for a file, and a name not UTF-8 inside a word, as `--file=%f`, was not the file's
- #️⃣ **Checksum files** - a name with a carriage return in it, which coreutils writes as `\r`, was not understood, and one written here lost it; an escaped name in the BSD form, `\SHA256 (…) = …`, was not understood; and a file starting with a byte order mark had its first line misread
- 📦 **An archive by a path ending in a separator** - `box.zip/`, as a directory is typed, said there was no such directory
- ♻️ **An archive written over** - the same size and in the same tick of the clock, its old listing could still be shown
- ⇥ **Tab on a short ending** - in Alt+P, `.tgz`, `.txz`, `.tbz2` and `.tzst` went on to a `.zip` added to them, not to the next format

## [0.46.0] - 2026-11-09

### ✨ Added
- ↩️ **Undo** - **Ctrl+Z** in the panels takes back the last rename, copy, move or move to the trash, and the one before it, up to 32 jobs back. Copies are deleted, moves and renames put back - names that were swapped or went round in a chain together - and what went to the trash restored, on Linux and Windows; macOS says it cannot. A step whose target has changed since - a copy worked on, a name taken - is refused and asked about, so an undo never takes what was not the job's. A copy or move that wrote over something, or merged into it, is not kept to undo
- 📝 **The directory as text** - **Ctrl+E** opens the panel's names in the editor, a numbered line each, as vidir has them: edit a line to rename, delete it to delete, duplicate it to copy. Saving shows the plan, Enter runs it as one job - deletes, then the renames together, then the copies - and Esc goes back to the lines. A line that cannot be had says which and why. Ctrl+Z takes it all back
- 👯 **Duplicate finder** - **Alt+D** groups the files of the directory, or of what is selected, by size, confirms them by SHA-256, and feeds the groups to the panel with all but one of each selected, ready for F8. Empty files, links and second names of one file are left out
- 🧺 **File basket** - **Alt+B** gathers what is chosen from anywhere; **Alt+Shift+B** shows the basket in the panel, all of it selected, for F5, F6 or Alt+P, and Alt+B there takes out of it. It follows renames, and lets go of what is gone
- 📜 **Follow mode** - **F** on text in the Viewer follows the file as it grows, as `tail -f`, matches still marked; a log turned over or cut short is read again from its start. Scrolling up stops it
- 🌿 **Git from the panel** - **Alt+G** stages, unstages or throws away the changes of what is chosen, asking first before that, or shows the file side by side with HEAD's
- 🕰️ **Any commit as a folder** - **R** on Alt+G lists the branches, remote branches, tags, stashes and last commits, each with its age and subject, narrowed as typed, and opens the one chosen as a read-only folder, as an archive is gone into: F3 views a file as it was, F5 copies it out, Shift+F3 compares it with today's. A revision typed - `HEAD~3`, a hash - opens as written
- 🗂️ **Dossier** - **Alt+R** sums the directory up: what kinds of file take its room, the largest and the newest, its code's languages by lines, git's commits over the last eight weeks, and how much of it is a copy of something else
- 🧮 **Info column** - an F11 option, filled per extension by the commands in the new `columns` file - a picture's size, a song's length, a PDF's pages - run in the background and kept until a file changes. Sortable, numbers as numbers
- 🏷️ **Rename by what is inside** - multi-rename takes `[Exif:date]`, `[Exif:day]`, `[Exif:time]`, `[Exif:make]`, `[Exif:model]`, `[Tag:artist]`, `[Tag:title]`, `[Tag:album]`, `[Tag:track]`, `[Tag:year]`, `[Pdf:title]` and `[Pdf:author]`, read from JPEG, PNG, WebP and raw EXIF, ID3, FLAC, Ogg and MP4 tags, and PDFs. A file without what is asked of it is refused rather than left with no name
- 🕹️ **High scores** - F1 ends in an arcade table of what has been done with fm84 - bytes copied and moved, files renamed, things deleted, copies found, the longest job - and eight achievements. INSERT COIN while it is empty. Kept in `scores` beside the config
- 🚗 **Outrun progress bar** - an F11 option: a job drawn as a car driving down a neon grid towards the sun, the further the more done. Esc swerves it off the road
- 💥 **Burst what is deleted for good** - an F11 option: the rows burst into pixels before a delete for good takes them. Never for the trash
- ⚡ **Turbo** - an F11 option: every theme's neon turned up, scanlines over the panels, the logo blinking in F1

### 🛠️ Changed
- 🎹 **Keys apart from what they do** - in F1, in every popup's keys, in the F-key bar and in the Viewer's and Editor's bars, each key drawn in a colour of its own, in every language
- 💜 **F1's headings** - centred over their parts, a blank line under each

---

## [0.45.0] - 2026-11-06

### ✨ Added
- 🌐 **Six more languages** - **Nederlands**, **Dansk**, **Gaeilge**, **Română**, **Български** and **Српски (ћирилица)**, every word of each built in, for twenty-three in all. Automatic finds them in a locale by `nl`, `da`, `ga`, `ro` and `bg`; Serbian stays in the Latin alphabet unless the locale asks for Cyrillic, as `sr@cyrillic` or `sr-Cyrl` does. Irish counts take five forms, 7 to 10 apart from 3 to 6 - 3 chomhad, 7 gcomhad, 20 comhad - and Romanian says 20 de fișiere, as 2 to 19 do not
- 💽 **Room checked before a copy** - a copy, a move to another disk or Alt+S adds up what it will write to each filesystem before writing any of it, and one without the room says how much is needed and how much is free: **R** looks again once some has been made, **C** goes on anyway, **Esc** stops with the reason in the status bar. Asked rather than refused, as a file written over gives its room back and a filesystem may compress
- ✔️ **Verify copies** - an F11 option that reads each file a copy, a move to another disk or Alt+S writes back from the device - flushed, and let go of from memory, first - and compares its SHA-256 with the original's before it takes its place. One that reads back differently is thrown away and asked about as any failure is, so a move never deletes an original whose copy is bad. The bar counts each byte twice. For USB sticks and network mounts
- 🗺️ **Space map** - Alt+Shift+Enter also puts a bar behind each row, as long against the largest entry as the entry is, as ncdu draws it, growing as the directories are counted. The lines under the panels give the cursor's entry its share, as `42% of 12 GiB`. It stays with the directory it was asked for in
- 🎨 **Pacman** - a theme of an arcade maze at night: maze-blue borders and cursor on black, yellow directories, and the four ghosts' red, pink, cyan and orange for the rest
- 💜 **The FM84 logo in F1** - between the keys and About, its blocks in the theme's directory colour and their shading in its border colour

### 🛠️ Changed
- 🔤 **Languages in the order of the alphabet** - F11 lists English, then the rest by each one's own name, a Greek or Cyrillic one by how it is spelt in Latin letters

---

## [0.44.1] - 2026-11-06

### 🐛 Fixed
- 🏷️ **Multi-rename never writes over a file** - on a drive that takes two names for one, as a FAT stick on Linux takes `ax` and `Ax`, a second name the table had told apart from the first was renamed over it. It is refused and named, and the first stays
- 🔤 **Multi-rename and names that are not UTF-8** - two whose names only read alike as text were marked as given twice, and nothing could be renamed until they were changed. They are told apart by their bytes
- 💥 **Times at the clock's end** - a file dated as far ahead as the system clock goes crashed Shift+F2 and Alt+S, which added two seconds to it; a tar header dated past it crashed the listing; and a Modified age further back than the clock goes, as `>300000000000y`, crashed Find files. The times are compared by their gap, the tar entry has no time, and the age is not understood
- 🕛 **A day without a midnight** - where summer time starts at 00:00, as it did in Brazil, a Modified date of that day in Find files was not understood. It starts at its first minute

### 🛠️ Changed
- 🔁 **Ctrl+U swaps whole panels** - filter, git marks and watcher go along, so neither directory is read again
- 📖 **A shorter README** - one line per feature and the everyday keys; the full reference is in `doc/USAGE.md` and every key in `doc/KEYS.md`

---

## [0.44.0] - 2026-11-06

### ✨ Added
- 🌐 **Nine more languages** - **Hrvatski**, **Македонски**, **Magyar**, **Slovenčina**, **Čeština**, **Polski**, **Svenska**, **Español** and **Português (Brasil)**, every word of each built in, for seventeen in all. F11's Language picks one, or Automatic finds it in a locale by `hr`, `mk`, `hu`, `sk`, `cs`, `pl`, `sv`, `es` or `pt`. Counts take each language's own forms: Polish says 2 pliki and 22 pliki but 12 and 21 plików, Slovak and Czech give 2 to 4 a form of their own and 21 the many form, Macedonian takes 21 as one, Hungarian keeps a noun singular after any number, and Brazilian Portuguese counts nothing as one. Each has its own quotes - „“ in Czech, Slovak and Macedonian, „” in Polish and Hungarian, ”” in Swedish, »« in Croatian, «» in Spanish with its opening ¿, “” in Portuguese - and Spanish names the keys as its keyboards do, Mayús, Intro and Supr

---

## [0.43.0] - 2026-11-06

### ✨ Added
- 🌐 **Seven more languages** - **Türkçe**, **Norsk bokmål**, **Deutsch**, **Italiano**, **Ελληνικά**, **Français** and **Slovenščina**, beside English and Srpski, every word of each built in. F11's Language picks one, or Automatic finds it in `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` or `LANG` - `tr`, `nb` (and the older `no`), `de`, `it`, `el`, `fr` and `sl`. Counts take each language's own forms: French counts nothing as one, and Slovenian has a form for two of a thing, as in "2 datoteki". Each writes the keys as its keyboards print them - Strg and Umschalt in German, Maj and Entrée in French, Maiusc and Invio in Italian - and its own quotes and question marks: « » and a space before `?` in French, » « in Slovenian, `;` in Greek. The letters to press stay the same in all of them

---

## [0.42.0] - 2026-11-05

### ✨ Added
- 🔭 **Find files by more than a name** - Alt+F7's form has **Size** and **Modified** fields beside Name and Containing, and a switch that makes Containing a regular expression. Size as `>10M`, `<1K`, `>=`, `<=` or `1M..10M`, in K, M, G and T of 1024; Modified as an age - `<7d` in the last week, `>1y` older than a year, `1d..7d` between, in `min`, `h`, `d`, `w`, `mo` and `y` - or a date, `2026-10-01` that day, `>2026-10-01` after it, `2026-10-01..2026-10-31` from one to the other, the days whole. In a regular expression `^` and `$` are each line's ends, and lower case matches either case. **Tab** goes through the fields and the switch, **Space** turns it on, and a field that will not read says why
- 📥 **Feed found files to a panel** - **F** on the results puts them in the active panel as one list under the directory the search started in, each by its path from there, as Ctrl+B lists, to be copied, moved, deleted or renamed together. The path bar says `found`; a reread drops what has gone, a rename keeps it under its new name, and Ctrl+B or going elsewhere goes back to the directory
- 🔄 **Synchronize directories with Alt+S** - the panels' directories compared all the way down, on a thread of its own, and a plan of what differs: an entry on one side only is copied across, of two files the newer one is copied over the older, and two of the same age but not the same size, or a file meeting a directory, are left for you to say. Each row shows both sides' sizes and dates, the newer brighter. **→** and **←** copy that way, **Del** deletes from the side that has it alone, **Space** leaves it, **>** and **<** make one side as the other is, deleting what only it has, and **R** puts back what the compare said. **Enter** runs it as one job with the progress bar - a second Enter first when it deletes, unless Confirm delete is off - writing over what is in the way and deleting to the trash when F11 says so. Hidden entries are left out unless F11 shows them, links are compared as links, and times two seconds apart count as the same, as FAT keeps them. Not inside an archive, nor with one directory inside the other
- ↩️ **Enter keeps the indent** in the editor - the new line starts as indented as the one it came from, as far as the cursor, and a line left with nothing but its indent is emptied
- 🧪 **Find and replace by regular expression** in the viewer and the editor - **Alt+R** in the Find or Replace prompt switches between text and an expression, the prompt saying which. Lower case matches either case, and a replacement fills in `$1`, `${name}` and `$0` from each match
- ⇥ **Indent and comment lines** in the editor - **Tab** on a selection of lines indents each a step, **Shift+Tab** brings them, or the cursor's line, a step back; a tab in a file indented with tabs, F11's tab width of spaces otherwise. **Ctrl+/** - or Ctrl+_ or Ctrl+7, as terminals send it - makes the lines comments with the file's own mark (`//`, `#`, `--`, `;` and the rest), at the shallowest indent so a block stays lined up, or makes them code again. The lines stay selected for another press, and each is one step to undo
- 🌐 **Languages** - every word fm84 shows can be translated, and **Srpski (latinica)** is the first: F11's new **Language** row picks one, or Automatic, which follows `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` and `LANG`. The keys stay the keys - `Y`, `N`, `A` - whatever the words beside them. The translations are built into fm84; columns, labels and forms widen to fit a longer word

### 🔧 Changed
- 🔢 **One is one** - "1 line", "1 day ago", "1 difference" and the like, where a count of one used to read as many

---

## [0.41.0] - 2026-11-02

### ✨ Added
- 🏷️ **Git marks** - at the end of each name, what git says of it: **M** modified, **S** staged, **?** untracked, **!** ignored, **U** in conflict. A directory shows the strongest of what is changed inside it, and inside an untracked or ignored one everything is marked as it is. Git is asked on a thread of its own once the listing is in, one at a time for each panel however often it is reread, so a large repository never holds the panel up; names match whichever way an accent is written. Under Ctrl+B each file has its own. On by default; F11's **Git marks** turns them off
- 🧾 **User menu with Alt+M** - commands of your own, as F2 is in Midnight Commander, from `menu` beside the config, a `label = command` line each. Each runs in the shell in the panel's directory, with the terminal handed over until Enter is pressed after it. `{file}`, `{name}`, `{files}`, `{dir}` and `{other}` reach the shell as variables rather than pasted in as text, so a name with spaces, quotes or a `$` arrives whole. **Enter** or **1**…**9** runs one, **E** edits the menu, which the first Alt+M makes with examples
- 🧰 **Open with, Alt+O** - the programs the entry under the cursor can be opened with, to pick one: your own for its extension, then on Linux and the BSDs the applications the desktop says take its type - from the same files `xdg-open` reads - then the system's default, and on Windows its own Open With dialog. One marked `[terminal]` runs in this terminal. Inside an archive the file is copied out first
- 🗂️ **Programs by extension** - `open` beside the config, a line each as `pdf epub = zathura`, `*` for every file and a leading `!` for a program that runs in the terminal. The first line that fits is what **Enter** and **Shift+Enter** open a file with, in place of the system's choice; Alt+O's **E** makes the file, with examples
- 🏷️ **Multi-rename** - **F2** with a selection renames every entry selected by a pattern: `[N]` the name, `[E]` the extension and `[C]` a counter, `[N2-5]` for some of the letters and `[C10+5:3]` for where the counter starts, its step and its digits; then Find and Replace, and a change of case last. A table of old names beside new ones follows every key, marking any that cannot be had, and nothing is renamed until none is. Names that go where another is leaving are moved through names of their own first, so none is written over

### 🐛 Fixed
- 🌳 **Patterns in flat view** - `+`, `-` and Ctrl+S go by each file's own name, so `test_*` or `Cargo.toml` finds files however deep; one with a `/` inside it, and a plain word in the filter, still go by the path
- 🔗 **A hard link to a symbolic link** links the file it points at, the same on every system, rather than on Linux a second symlink that could point at nothing from where it was put

---

## [0.40.0] - 2026-10-30

### ✨ Added
- 🕰️ **Directory history with Alt+↓** - every directory either panel has been in this run, across all their tabs, newest first and each once, opening on the newest that is not where the panel is. Typing narrows it to the paths that hold every word typed, in any order, lower case matching either case; **Enter** goes, and one gone since is said to be
- 🌳 **Flat view with Ctrl+B** - every file under the panel's directory in one list, by its path from there, as Total Commander's branch view; sorted by size, it finds what takes the space. Directories are walked, not listed, links to them not followed, and pseudo-filesystems not gone into. Every operation works on the files, F2 renaming one where it is; inside archives too, and with Ctrl+S's filter. Ctrl+B again goes back, onto what holds the file the cursor was on. At most 100000 files, and Esc stops a walk that takes too long
- 🎨 **Two themes** - **Military**, olive drab and khaki with brass titles and an amber marker, and **Picard**, a starship's console in orange, periwinkle, lavender and tan on black

---

## [0.39.0] - 2026-10-30

### ✨ Added
- 🧪 **Filter a panel with Ctrl+S** - only what a pattern matches is shown, narrowing as it is typed, for a directory of thousands where search only moves the cursor. A word on its own is looked for anywhere in the name; `*`, `?` and `[a-z]` work as for `+`, several separated by `;`, and the pattern takes directories as well as files - one ending in `/` only directories. **Enter** keeps it, shown in the path bar; **Esc** puts back the filter there was; an empty one shows everything again. `..` always stays, and what is selected but filtered out is let go, so a copy or delete never takes what cannot be seen. The filter belongs to its directory: rereads are narrowed too, Ctrl+U takes it along, and going anywhere else drops it
- 🔗 **Hard links** - **Tab** in Alt+F5's dialog makes hard links instead of symbolic ones: another name for the same file, which outlives the original. Files only, on the same filesystem; a directory among them is named, and the rest are still linked
- 🚪 **Shift+F10** quits without moving the shell - `cd84` stays in the directory it started from, for the times fm84 was only for a look around

---

## [0.38.0] - 2026-10-29

### ✨ Added
- #️⃣ **Checksums with Alt+H** - of what is selected, or of the file under the cursor, a directory's files all the way down. SHA-256, SHA-512 and MD5 are worked out together in one reading of each file, as a job with the progress bar and Esc, and shown in one popup the size of the others, wrapped and never cut: **Tab** or **→** shows the next algorithm's, **Shift+Tab** or **←** the one before, at once. **C** copies them - one file's checksum alone, for pasting where it is to be compared - and **Enter** writes them as `sha256sum` does, to `name.sha256` for one file or `SHA256SUMS` for several, and lands on it. On a checksum file - `*.sha256`, `*.md5`, `SHA256SUMS` and the like, from `sha256sum`, `md5sum` or in BSD's `SHA256 (name) = …` - it checks the files it names instead, the failures first. What cannot be read is listed as such, not asked about
- 🗂️ **Keep both on a name clash** - **K** in the question about a file in the way keeps it and writes the new one beside it as `name (2).ext` - `src (2).tar.gz` for an archive, `.bashrc (2)` for a dotfile - numbering on past any already taken; **B** does so for every file after it too. F11's When destination exists has it as well, and Pack and writing a checksum file go by it

---

## [0.37.0] - 2026-10-29

### ✨ Added
- 🗃️ **Pack with Alt+P** - what is chosen, packed into a new `.zip`, `.7z`, `.tar.gz`, `.tar.xz`, `.tar.bz2` or `.tar`, as a job with the progress bar and Esc, asking about what cannot be read. The dialog opens on the other panel's directory with a name from what is packed, and **Tab** goes through the formats by the ending of the name. Modes, times and links go in as they are, and a 7z is packed solid, as 7-Zip packs one. It is written beside where it goes and put there whole, so a cancel leaves nothing, and an archive made inside the directory being packed leaves itself out. One already at the name is written over only when F11 says Overwrite; afterwards the panel showing it lands on it. A zip or a 7z cannot hold a name that is not UTF-8, which is asked about; a tar keeps it. `.tar.zst` is read but not made

---

## [0.36.0] - 2026-10-29

### ✨ Added
- 🗜️ **More archives** - `.7z`, and tars packed with zstd, xz or bzip2 (`.tar.zst`, `.tar.xz`, `.tar.bz2`, and `.tzst`, `.txz`, `.tbz2`) go in as directories, as `.zip` and `.tar.gz` do. Each compressed tar is read on past its first stream, so files joined end to end - as pigz, pzstd and pbzip2 write them - are one archive. A 7z is listed from its header without unpacking anything; one packed solid, as 7-Zip does by default, unpacks what comes before a file to reach it
- 📤 **Alt+F9 extracts a whole archive** - as in Total Commander: the one under the cursor, or the one the panel is in, into the other panel or wherever the dialog is told. **Ctrl+F9** too, for desktops that take Alt+F9 for hiding a window
- ⚖️ **Shift+F3 inside archives** - a file inside an archive compared with one on the disk or inside another archive, each copied out first; the diff is headed with the paths the panels show

### 🐛 Fixed
- 🔐 **An encrypted 7z** says it needs the password, as it is gone into when its names are encrypted and as a file is copied out of it otherwise, rather than that it is packed by a method fm84 does not know
- 📋 **Running the tests** no longer puts what they copy on the clipboard of the terminal they run in

### 🛠️ Changed
- 🦀 **Rust 1.93 or newer** to build, for the crate that reads 7z

---

## [0.35.0] - 2026-10-29

### ✨ Added
- 📦 **Archives as directories** - Enter on a `.zip`, `.tar`, `.tar.gz` or `.tgz` opens it in the panel, and its directories open as any do. The path runs through it - `~/photos.zip/2024` - so tabs, history, bookmarks, Ctrl+L and remembered directories all work inside one, and Backspace at its top comes back out onto the archive. Read-only: renaming, making, deleting, moving, copying or linking into it, Alt+A and F4 say so and change nothing
- 📋 **Copy out with F5** - a file or a directory whole, to the other panel or wherever the dialog is told, as a job with the progress bar, Esc, the questions about files in the way and Retry/Skip/Abort. Times and permissions come out as the archive kept them, and links as links
- 👁️ **F3, F12 and the detail lines inside an archive** - F3 copies a file out to a scratch directory and shows it, removed when fm84 quits; the preview reads the head of an entry in place, and the lines under the panels give its exact size, time, mode, a tar's owner, and whether a zip entry is encrypted. Space and Alt+Shift+Enter size directories from what the archive says, at once
- 🛡️ **Safe to open** - a name that would land outside where it is copied to (`../`, an absolute path, a drive) never gets into the listing, nor anything that would be written through a link in the archive. A file named like an archive that will not read says why, and the panel stays where it was
- 🚀 **Shift+Enter / Ctrl+O** - open what is under the cursor with the program the system opens it with, as Enter did before it went into archives; an archive too. Ctrl+O is for terminals that send Shift+Enter as plain Enter

### 🛠️ Changed
- ↩️ **Enter and double-click on an archive** go into it rather than opening it with the system's program; Shift+Enter and Ctrl+O do that now

---

## [0.34.0] - 2026-10-29

### ✨ Added
- 📍 **cd84 - leave the shell where fm84 was left** - a program cannot change its shell's directory, so quitting fm84 dropped you back where you started. `cd84` is a shell function that runs fm84 and, on quitting, goes to the directory of the active panel, passing on its arguments and its exit status. fm84 prints it itself - `eval "$(fm84 --shell-init bash)"` in `~/.bashrc`, and the same for zsh, fish and PowerShell - so it matches the binary it came with, and `cargo install` users get it too. Any directory name works, a trailing newline or bytes that are not UTF-8 included, and the shell stays put if fm84 did not quit normally
- 📝 **--choosedir FILE** - what `cd84` is built on: on quitting, fm84 writes the active panel's directory to `FILE`, exactly as it is named and with nothing after it, for any other wrapper that wants it

---

## [0.33.2] - 2026-10-29

### 🐛 Fixed
- 📏 **Directory sizes as du gives them** - a file with several hard links was counted under each of its names, and sizing `/` walked into `/proc` and `/sys`, where one file alone claims the size of all memory. Each file now counts once, and filesystems the kernel makes up count nothing. A copy's progress still counts every link, since it writes each
- 💿 **Mounts in the drive strip** - one mount point whose name was not UTF-8 emptied the whole strip; a newline or a backslash in a mount's name came through as the kernel's escape for it; and `/development`, `/system` or anything else merely starting like `/dev`, `/sys`, `/run` or `/proc` was left out as machinery
- ⎋ **Esc during a copy** - pressed just as a question was on its way, it found nothing to answer, and the question came up anyway, waiting on a second answer. It is taken as answered
- 🔗 **A link written over** - a copy onto a symlink removed the link before putting the file in its place, so a failure then left neither. The file takes the link's place in one step
- 📍 **The session file** read `%+1` in a path as a byte, though a sign is no hex digit

---

## [0.33.1] - 2026-10-29

### 🐛 Fixed
- 🔼 **A file named `...`** was taken for the `..` row above it, whose name its stem matched: Enter on it went up a directory, and it could not be selected, renamed, copied, moved or deleted. The parent row is told apart by the name on disk
- 🪟 **Opening a file on Windows** went through `cmd /C start`, which read the path as a command line: a file named `x&calc` ran calc, and `%VAR%` in a name was expanded. Files are handed to the shell directly
- 🔗 **Space on a link to a directory** counted the size of everything it pointed at - all of `/`, or a slow mount, for a link to one. It is selected and left uncounted, as Alt+Shift+Enter already left links out

---

## [0.33.0] - 2026-10-25

### ✨ Added
- ┃ **Scroll bars in the Viewer and the Editor** - drawn into the frame's border, down the right for the lines and along the bottom for the columns, each only when there is more than fits, so the text keeps every column and row it had. A click on the track scrolls a page that way; the thumb can be dragged, and follows the pointer, off the bar too, until the button comes up. In the editor they move the view as the wheel does, leaving the cursor where it is
- 🎨 **Scroll bar style in F11** - Heavy `┃━` (the default, the border's own line drawn thicker), Double `║═`, Dashed `╏╍`, Block `█`, Shade `▓` or ASCII `#`, in the title's colour. Saved as `scroll_bar` in the config
- 🔀 **Switch git branches** - a click on a panel's branch lists the repository's local branches, the one checked out marked. Enter, or a click on one and a second on it, switches there with `git switch`, and both panels are read again. When git refuses - edits the switch would lose - its reason is shown and nothing changes. Git runs on a thread of its own: the list is waited for two seconds at most, and a switch that takes longer is taken in when it is done
- 🗂️ **Size every directory at once** - Alt+Shift+Enter, as in Total Commander, or Alt+Enter where the terminal cannot report Shift with Enter. Four are counted at a time, top to bottom, and the rest show `…` while they wait. A directory counted before is counted again, and shows its running count until it is done. Links to directories are left out, since one to / or a slow mount would walk all of it. Esc stops it, and so does leaving the directory, unless the other panel is in it

### 🐛 Fixed
- 🌈 **Stale lines in the editor** - pasting over a selection as many lines long, or undoing Replace all, left the lines after the first showing the text they had before, though the file held the new. Every line an edit rewrites is drawn again
- 📂 **A file vanishing from a panel** - a slow reread still on its way could land after a newer one and take back what it showed: a file a copy had just made disappeared, and stayed gone until something else changed in the directory
- 🈳 **Wide characters** - CJK text and emoji take two columns, and were counted as one: in the editor the cursor could go off the right edge and a click picked a character twice as far along; in the Viewer a click did the same, and Ctrl+F left a match after them off screen
- ⚖️ **The diff's headings** cut the last three characters off a file's name when its path had to be shortened
- 🔢 **Sizes just under a unit** - 1 048 575 bytes read `1024 KiB`; a size is rounded before its unit is chosen, so it reads `1 MiB`
- 🦀 **A long name of emoji** - copying or saving a file whose name was 63 four-byte characters failed with "File name too long": the temporary written beside it took 64 characters of the name, not 64 bytes

### 🛠️ Changed
- ⏩ **Space on a directory goes first** - sized ahead of any waiting from Alt+Shift+Enter, since it was asked for on its own

---

## [0.32.1] - 2026-10-24

### 🐛 Fixed
- ⌨️ **Alt+\* in kitty** - with kitty's keyboard protocol on, a chord with Shift in it came as the key unshifted: Alt+\* arrived as Alt+8, inverted nothing, and with eight tabs open went to the eighth. The shifted character is asked for as well, so it inverts the selection again
- 📜 **Jumping to a difference near the end of a diff** scrolled past the last row, leaving the bottom of the view empty, and the next ↑ jumped back. The last row now stays at the bottom
- 📜 **F1 after the window grew** - scrolled to its end and then given more room, it took several presses of ↑ before it moved. It keeps to what the room allows
- ▏ **The cursor behind a question** - over the editor, Save changes?, the file changed on disk and the large-file question left the terminal's cursor blinking in the text beside them. It shows in the editor only with nothing over it

### 🛠️ Changed
- 🗂️ **The source split into modules** - the six largest files, the biggest of them nearly 6,000 lines, are folders of files a concern each: `app`, `ui`, `input`, `fs_ops`, `viewer` and `options`, with their tests beside them by topic. Nothing changes in how fm84 behaves

---

## [0.32.0] - 2026-10-24

### ✨ Added
- 📜 **F1 scrolls** - the arrows, PageUp/PageDown, Home/End and the mouse wheel move through it when it is longer than the panels, and the corner says which lines show. It opens at the top
- 💡 **About in F1** - after the keys: the version, the description, what fm84 is built with, the copyright, the licence and the repository. The version, description, licence and address come from Cargo.toml, so they follow each release
- 🖱️ **The wheel in F11** - scrolls the options list as ↑/↓ do, except while a command is being typed into it

### 🛠️ Changed
- 📐 **One width for every popup** - 60% of the screen, as F1 and F7 always were. Copy, Move and Symlink, Find files, Alt+A, Bookmarks and the questions asked during a copy were 64-80%
- 📏 **Popups keep to the panels** - every popup is centred over the panels and no taller than they are, so the top bar, the path bar, the status bar and the key bar always show. F11 used to run over them on a short terminal; it scrolls within the panels instead
- 🗂️ **F1 in two parts** - Keys and About, each under a heading, as F11 groups its options

---

## [0.31.0] - 2026-10-24

### ✨ Added
- 🔗 **Symbolic links** - Alt+F5, or Ctrl+Shift+F5 as in Total Commander where the terminal lets it through (kitty keeps it for reloading its config), makes a link to what is chosen. It asks where, as F5 does: for one entry, file or directory, its name in the other panel, ready for another; for several, the other panel's directory, with a link in it for each under its own name. Each points at the absolute path of what it links to. Nothing already there is written over: an entry that cannot be linked is named, and the rest are still made. On Windows it takes Developer Mode or the right to make links
- ⚖️ **Compare directories** - Shift+F2, as in Total Commander, selects in each panel what differs from the other: an entry only it has, and of a file both have, the newer one, or both when the times agree and the sizes do not. Times within two seconds count as the same, as FAT keeps them no finer. Directories both have are not gone into. What was selected before is replaced, ready for F5 to copy across, and the status bar says how many differ
- 🪞 **Compare files** - `=` or Shift+F3 shows two files side by side: two selected in the panel, or the file under the cursor against the one of the same name in the other panel, or failing that the one under the cursor there. Between them, the marks `diff -y` uses - `|` changed, `<` only on the left, `>` only on the right - and the lines that differ shaded. F3 or N goes to the next difference and Shift+F3 or P to the previous; the arrows, the page keys and the wheel scroll both sides together. The diff is Myers', the one `diff` and git use, on lines, written for fm84 rather than brought in. Files that are the same, that differ only in line endings, or that are not text are only spoken of, in the status bar - for binaries, the first byte that differs
- ▏ **Cursor shape** - F11 sets the cursor in every field and in the editor to a Bar, a Block or an Underline, blinking or not, or to Classic, the reversed cell fm84 drew before, for a terminal that cannot be told a shape. Saved as `cursor` and `cursor_blink`; on exit the terminal gets its own shape back

### 🛠️ Changed
- ▏ **The terminal's own cursor** - fields and the editor show the terminal's cursor, a blinking bar unless F11 says otherwise, where they drew a reversed cell of their own. With the cursor at the end of what is typed, it sits straight after the last character: a directory being renamed reads `[doc]`, not `[doc ]`
- ⌨️ **Kitty's keyboard protocol** - asked for where the terminal has it (kitty, foot, WezTerm, Ghostty, Alacritty), and given back on exit, around the external editor and after a crash

### 🐛 Fixed
- 🎹 **Ctrl+F3, and Shift+F3 in the Viewer and the Editor, never arrived** - most terminals send F3 with a modifier in the form they report where their cursor is, and it was taken for that and dropped. With kitty's keyboard protocol they come through; elsewhere they still cannot, which is why Compare files has `=` as well

---

## [0.30.0] - 2026-10-23

### ✨ Added
- 🔐 **Change attributes** - Alt+A, as in Total Commander, changes the permissions, owner, group and modified time of what is selected, or of the entry under the cursor. Each field opens on what the entries have in common, or empty where they differ, and one left as it opened, or emptied, changes nothing. The mode is octal (`755`, `4755`) or as `chmod` takes it (`u+x,go-w`, `a=rX`, `+t`), so entries whose modes differ can each gain or lose a bit; with one entry, the `rwxr-xr-x` it comes to is shown as it is typed. Owner and group go by name or number, and the time as `2026-10-23 14:02:11`. Something typed that cannot be read is said so before anything changes, and the form stays to fix it; an entry that refuses is passed over and named, and the rest still change. Tab, or a click on a field, moves between them, a click putting the cursor where it lands. Links are followed, as `chmod` and `chown` follow them. On Windows only the time
- 🌿 **Git branch** - after a panel's path, the branch its directory is on when it is in a repository, or the commit when none is checked out. Read from the repository's own files - worktrees and submodules too - on the thread that reads the directory, so there is no git to run and nothing to wait for. It is the first to give way when the path needs the room
- 👤 **user@host** - who fm84 runs as and where, by the logo with the border between, reversed when it is root. Left off on a terminal too narrow for it

### 🐛 Fixed
- 🎹 **F3 Next showed over a picture**, and over the notice F4 raises on a binary file, where there is nothing to find. It shows only while there is text to search

---

## [0.29.0] - 2026-10-23

### ✨ Added
- 🔖 **Bookmarks** - Ctrl+D lists the directories kept to go back to. Enter, or 1 to 9, takes the active panel there; A or Insert keeps the panel's directory, after the one highlighted, and only highlights it when it is kept already; D or Delete forgets one, and Shift+Up and Shift+Down move it in the list. The panel's own directory is marked, and the list opens on it. One gone since is said to be, as Ctrl+L says, and the panel stays put. They are kept in `bookmarks` beside the config, a `bookmark = path` line each, read afresh each time so a hand edit shows
- 🔃 **Sorting from the panel** - Ctrl+F3 sorts by name, Ctrl+F4 by extension, Ctrl+F5 by date and Ctrl+F6 by size, as in Total Commander, and a click on a column heading does the same. The key they are sorted by already turns the order round; another starts ascending. The heading sorted by carries ↑ or ↓, and both panels follow, kept as F11 keeps it
- 🔁 **Swap the panels** - Ctrl+U, as in Midnight Commander: each takes its tabs, cursor, selection and history to the other side, and the focus goes with the one it was in
- 🪞 **Same directory in the other panel** - Alt+I sends the other panel to the active one's directory, its cursor on the same entry
- 📋 **Copy paths and names** - Ctrl+C puts the full paths of what is selected, or of the entry under the cursor, on the clipboard, a line each, and Alt+C the names alone; on `..`, the panel's own directory. It goes over OSC 52, and the built-in editor pastes it either way. The status bar says what was copied until the next key
- 🖱️ **A click on a panel's path edits it**, as Ctrl+L does, in that panel. A click anywhere else puts the field away, as Esc does, and is still the click it was
- 🎹 **The key bar answers clicks** - a click on a label along the bottom presses that key, F10 quitting as the key does

### 🛠️ Changed
- 🎹 **The key bar shows what the screen answers** - in the Viewer F3 and F10, in the Editor F2, F3, F4 and F10, rather than the panels' twelve everywhere. F8 is named Trash or Delete as F11 has it, and F7 is Mkdir, Shift+F4 being the one that makes files

### 🧪 Tests
- Tests never write the config, session or bookmarks files, so one that changes an option cannot touch the config of whoever runs them
- Sorting, bookmarks, swapping the panels, copying paths, and clicks on paths, headings and the key bar

---

## [0.28.0] - 2026-10-13

### ✨ Added
- 🧭 **Go to path** - Ctrl+L edits the active panel's path in place, in the line above it, and Enter goes there. Tab fills out a name as far as the entries agree, smart case, offering hidden ones only when they are shown or a dot asks for them; it reads on a thread of its own, so a mount that does not answer leaves Tab doing nothing rather than hanging. `~` is home, a path without a leading `/` starts from the panel, and `..` is worked out as `cd` does. A file is landed on, in the directory it is in. Somewhere that is not there is said to be, and the panel stays put, rather than climbing to the nearest parent as it does for a directory gone from under it
- ⏪ **Back and forward** - Alt+← and Alt+→ step through where the tab has been, as in a browser, landing on the entry the cursor was on. Each tab keeps its own, up to 50 steps back, and a new one starts with none. Every move counts - Enter, Backspace, Ctrl+←/→, a drive, Find files and Ctrl+L - but not a reread or a tab switched to, and a step is kept only once the panel gets there. A directory gone since is passed over, and one that cannot be read is dropped

### 🎨 Changed
- ✏️ **Every input field in the rename colours** - F5 and F6, F7 and Shift+F4, Alt+F7, the select, find, go to line and replace prompts, and a command typed in F11 were each drawn in colours of their own, some barely set apart from what was around them. They now all look like a name being renamed with F2, which every theme is checked to keep readable

---

## [0.27.0] - 2026-10-13

### ✨ Added
- 📖 **A man page** - `doc/fm84.1`: the command line, every key, the options, the files and environment fm84 reads, and its exit status. `man ./doc/fm84.1` reads it from a checkout, and the release archives carry it beside the binary. A test keeps its version in step with the program's
- 📦 **On crates.io** - `cargo install --locked fm84` builds and installs it, and the README says so

### 🧪 Tests
- Sizes, thousands, names and paths as they are drawn, find's matching and case folding, globs, and the Options dialog driven from the keys

---

## [0.26.2] - 2026-10-12

### 🐛 Fixed
- ⚙️ **The Options list went round** - Up on the first row jumped to the last, and Down on the last to the first. The highlight now stops at either end

---

## [0.26.1] - 2026-10-12

### 🐛 Fixed
- 🔭 **Find files could wait for good** - searching for text from `/` went into the system's own trees, and a file there - a USB-C port's state under `/sys` - never answered a read. `/proc`, `/sys`, `/dev` and `/run`, all but `/run/media`, are now left out unless the search starts in one
- 🔁 **Replace could go on for ever** - started partway through a file, with a replacement holding what it replaced (`let` to `/* let`), it went round the end a second time into the text it had put in. Replace all hung, and Y kept asking. It stops once round now, whatever is left
- 📜 **Wrapping a very long line slowed the viewer to a crawl** - every row laid out and searched the whole of its line, so a megabyte-long line wrapped onto fifty rows was gone through fifty times a frame: a tenth of a second for each key, a third with matches marked. Each line is now laid out once a frame, about 5 ms
- ⏱️ **Replace all in a highlighted file was slow** - each replacement highlighted its line again, so 60,000 took over a second. It now highlights once, at the end, in about a third of that
- 🔤 **Find files listed capitals first** - names were put in byte order. They now come as the panels list them, ignoring case unless F11 says otherwise
- 🧭 **F5, F6 and Alt+F7 used the directory a panel was leaving** - while it was still reading a slow one it was going to, they offered the old one. They now go by where it is going
- 🔗 **A move onto another name for the same file left it behind** - merging into a directory holding a hard link to the file being moved, the source stayed, and its directory would not go as not empty. The old name is taken away now, as `mv` does, without asking about writing over it

---

## [0.26.0] - 2026-10-12

### ✨ Added
- 🔭 **Find files** - Alt+F7, or Ctrl+F7 where the desktop takes Alt+F7, searches down from the active panel's directory by a name pattern as `+` takes it (`*.rs;*.toml`, `*/` for directories) and, if asked, for text in the files, lower case matching either case. It runs on a thread of its own: results arrive as they are found, with where it is looking, and Esc stops it. Directories each list straight after their parent, in name order; links to directories are not followed, hidden entries are passed over unless F11 shows them, files are read 64 KiB at a time, pipes and devices are never opened, and directories that cannot be read are counted rather than stopping it. Enter takes the panel to the result chosen, cursor on it, and the last search is offered again
- 🔁 **Replace in the editor** - Ctrl+R or F4 asks what to replace, offering the selection or the last thing looked for, and what with; then it goes from the cursor a match at a time - **Y** replace, **N** skip, **A** all the rest, **Esc** stop - round the end of the file and back to where it began, saying how many it replaced. It never looks inside the text it has just put in, so `a` to `aa` ends. Enter is not an answer, and Replace all is one step for Ctrl+Z
- 📜 **Wrap in the viewer** - W breaks long lines onto rows, after a space where there is one, and scrolling goes by rows, so a line longer than the screen can be read to its end. Finding, selecting and copying still go by whole lines - a copy gains no breaks, and a word split across rows is still found - while line numbers and Go to line count lines. The next file takes up W as the last was left

### 🛠️ Changed
- 🛑 **The editor asks before saving over changes made elsewhere** - a file written by something else since it was opened, as its time or size shows, is not saved over without a word: **O** overwrites, **R** reloads and drops the edits, **Esc** goes back to them. A save on the way out carries on to closing, or quitting, once answered. A file deleted in the meantime is said to be, and O saves it again

---

## [0.25.0] - 2026-10-12

### ✨ Added
- 🎯 **F5 and F6 ask where to** - the dialog has a field for the destination, filled in so Enter alone does what it always did: for a single file its path in the other panel, with the cursor at the end of the name to change it; for several entries, or a directory, the other panel's directory. What is typed is read as `cp` and `mv` read it - into a directory that is there, or one written with a `/` on the end, under each entry's own name; anything else is a new name for the one entry, in a directory that has to be there. A path that is not absolute starts from the panel you are in, so a bare name copies beside the original, and F6 with one renames it. `~` is home. Y and N now type into the field; Enter and Esc answer it
- ♻️ **Files already there are asked about one at a time** - as the copy or move reaches each, with both shown: size, date, and which is newer. **Y** overwrites it, **N** skips it, **A** overwrites it and every one after, **S** skips them all, **O** overwrites only those older than what would replace them, and **Esc** stops the job. Enter is not an answer, so a key pressed out of habit cannot write over a file. Directories are still merged, and the files inside them asked about. What was skipped stays where it was, on both sides, and the end says how many

### 🛠️ Changed
- ❓ **Ask, under F11's When destination exists, asks per file** - it used to ask once, before the job, for every name taken at the top; files in a directory being merged were written over without a word. Overwrite and Refuse are as they were

---

## [0.24.1] - 2026-10-10

### 🛠️ Changed
- 📦 **Smaller release binaries** - built with link-time optimisation, as one codegen unit and stripped of symbols, the binary comes down from 5.6 MB to 3.5 MB on Linux x86_64
- 🦀 **Rust 1.88 or newer to build** - said in the README and in `Cargo.toml`, where cargo checks it, rather than found out from a compile error. The crate now carries a description, keywords and categories, and leaves the screenshots out

---

## [0.24.0] - 2026-10-10

### ✨ Added
- ♻️ **F8 moves to the trash** - files and folders go to the system's trash, from where they can be put back. Shift+F8 (or Shift+Delete) deletes for good, and always asks first, whatever Confirm delete says. What the trash will not take - a read-only disk, one with nowhere to keep a trash - is asked about like any other failure, with D to delete it for good. **Delete to trash** under F11 turns it off

### 🛠️ Changed
- 🐌 **A dead network mount no longer freezes fm84** - reading a panel's directory, the once-a-second check for changes and free space, the drive list, and the detail lines and preview that follow the cursor all touched the disk on the thread that draws and reads keys, and on a mount that had stopped answering each one waited, with Esc and F10 unheard. They run on threads of their own now. On a disk that answers nothing looks different; on one that does not, the panel keeps showing what it did, the status bar says it is still reading, Esc stops waiting, and the other panel goes on working
- 🕰️ **Copies keep their modified times** - files and directories alike, and so does a move to another disk, which used to come out dated the moment it landed
- 🧾 **Popups wrap long lines** - an error naming a long path, or the names of a dozen files being copied, wrap at their spaces instead of running off the edge. Too many to fit are cut short with `…`, so the line saying which keys answer still shows
- 🖱️ **Only the left button clicks** - the right one moved the cursor as if it were the left
- 📅 **The detail line's date follows F11's date format**, ISO included

### 🐛 Fixed
- 💾 **F10 in the editor threw away unsaved edits** - it now asks Save, Discard or Cancel first, and leaves once answered
- 🔤 **A text file with a stray non-UTF-8 byte past its first 512 refused to open** - the viewer shows it, with a placeholder for the byte; the editor says it is not UTF-8 text, rather than opening it with the byte replaced for good
- 🧩 **A copy cut short left half a file under the real name** - each file is written beside its destination and renamed into place once whole, so a cancel, a failure or quitting mid-copy leaves nothing that passes for a finished copy
- ✅ **A mouse click cleared the selection in both panels** - clicking to make the other panel active lost a selection built by hand
- 🚧 **Keys reached the panel behind an error** - Space selected and letters searched in a panel the error covered. Esc or Enter puts it away, and nothing else gets past
- 📑 **Switching to a tab whose directory had become unreadable took over another tab** - the panel stayed put under the new tab's name. It is refused now, and the tabs stay as they were
- ↔️ **Lines past 65,535 columns scrolled back to the start** in the viewer and the editor - a minified file has them
- 🖼️ **The large-file question while stepping through pictures could only be answered with Esc**, which closed the viewer too
- 🪟 **Windows: a link to a directory would not delete**, directory symlinks and junctions alike
- ⚙️ **The config and session files could be left empty** by a crash or a full disk while they were written - they are written beside and renamed into place, like a save

---

## [0.23.0] - 2026-10-09

### ✨ Added
- 📑 **Tabs** - each panel keeps its own, in the row under its drives. Ctrl+T opens one beside the current tab in the same directory, Ctrl+W closes it (a panel keeps its last), Ctrl+PgUp and Ctrl+PgDn go round them, Alt+1 to Alt+8 go to that tab and Alt+9 to the last. Click a tab to show it, middle-click to close it. Each remembers its directory, cursor and selection, and with Remember directories on they all come back next time - a session from an earlier version still reads, as one tab a panel
- 🎯 **Select by pattern** - + and - select and deselect by a pattern such as `*.jpg;*.png`, with `*`, `?` and `[a-z]` as in the shell and lower case matching either case. Patterns pick files; one ending in `/` picks directories. * inverts the selection of files and Alt+* of directories too. Once a quick search is under way, - types into it as before
- ↔️ **Ctrl+Left and Ctrl+Right** open the directory under the cursor in the left or right panel, keeping the focus where it is; on a file, the directory it is in, on the file

### 🛠️ Changed
- 💿 **The drive strip scrolls when the drives do not all fit** - it was cut off at the edge of its half, leaving the drives past it out of reach of a click. It now shows as many as fit, with `<` and `>` at the ends while there are more that way, moved a page along by a click or the wheel, and follows the panel's drive and the one being chosen with Alt+F1 or Alt+F2

---

## [0.22.0] - 2026-10-02

### ✨ Added
- 🔎 **Find in the viewer and the editor** - Ctrl+F asks what to look for, offering the last thing looked for so Enter alone repeats it. F3 goes to the next match and Shift+F3 to the previous one, round the ends of the file, saying so when they wrap and when there is nothing to find. Every match on screen is underlined and the current one selected - ready for Ctrl+C in the viewer, and replaced by typing in the editor. A term all in lower case matches either case; one with a capital in it matches exactly. In hex view it searches the dump as it is drawn
- 🔢 **Go to line** - Ctrl+G and a number, in the viewer and the editor. Past the end goes to the last line
- ⌨️ **Command line** - `fm84 [LEFT [RIGHT]]` opens the panels in those directories, ahead of any remembered ones; `--help` shows the usage and where the config lives, and `--version` the version, both without needing a terminal. An unknown option or a directory that is not there is said in the shell, with exit status 2, before anything starts

### 🛠️ Changed
- ⎋ **Esc closes the viewer and the editor**, and F3 and F4 no longer do - F3 is the next match now, and closing on the key that opened it meant one press too many shut the file. The editor still asks about unsaved changes on the way out

---

## [0.21.0] - 2026-10-01

### ✨ Added
- 🧯 **A copy, move or delete asks when an entry fails** rather than stopping at it - a socket or a pipe in a tree being copied, a file that will not delete, a disk that fills. The job waits on **R** retry, **S** skip, **A** skip all or **Esc** abort, and says at the end how many were skipped. What is skipped stays where it was, and so does each directory holding it, so a delete keeps the path to it and a move keeps the source
- 🧵 **Directory sizes are counted in the background** - Space on a directory used to walk it before the interface could answer again, which on `/`, a large tree or a network mount meant seconds of nothing, with Esc unheard. The Size column now shows the running total with a `…` while it counts, several can count at once, and Esc stops them. Anything unreadable inside counts as nothing rather than failing the whole size, the way `du` carries on

### 🐛 Fixed
- ✅ **Selecting a file no longer selects another that reads the same** - selections were kept by the name as shown, and two names that are not valid UTF-8 can show alike. Picking one picked both, and F8 deleted both
- 🔤 **The rest of the lossy names are gone** - the external editor and the F9 terminal were handed the name as shown, opening a file that was not there; the cursor landed by it after a reread; remembered directories were saved by it and lost spaces at either end. F2 then Enter on an unchanged non-UTF-8 name renamed the file to its own lossy reading
- 💾 **Saving in the editor cannot destroy the file** - it was emptied the moment the save began, so a full disk or a crash partway left a truncated file. The new content goes beside it and replaces it whole once written. Through a symlink, the file it points at is saved; a read-only file is still refused
- 🔒 **A directory you cannot read no longer brings its error back every second** - entering `/root` moved the panel there while it went on listing the directory it came from, and the refresh found it changed each tick and raised the error again after every Esc. It is now refused, and the panel stays put
- 🚚 **A move merging into a directory renames each entry** rather than copying everything and then deleting the source - instant on one filesystem, and across them each source goes only once its copy is whole

### 🛠️ Changed
- 📜 **Released under the MIT License**, with the notice in every release archive

---

## [0.20.0] - 2026-09-29

### ✨ Added
- 🔢 **The preview shows a binary as a hexdump** rather than the words "Binary file" - the head of it in hex with the printable characters beside it, which is enough to tell a PNG from a zip or spot an ELF header without opening anything. The row is laid out to the pane: sixteen bytes where there is room, then eight, then eight without the offset, then four, so it still says something in half of an 80-column terminal. Built from the same row the viewer's hex mode uses

### 🐛 Fixed
- 🖼️ **Pictures are no longer stretched vertically** - the viewer worked out how many rows a picture came to by assuming every terminal's cells were exactly twice as tall as they were wide. Real ones are not: Victor Mono at 13pt in kitty measures 9x25, which drew every picture 39% too tall. The cell is now measured from the size the terminal reports in pixels beside its size in cells, and a 2:1 image comes out 2:1 on screen. A terminal that reports nothing, or something that is plainly not a cell, still gets the old assumption
- 🔤 **Files whose names are not valid UTF-8 can be used again** - a name is bytes on Unix, and one from an old archive, a foreign disk or a Windows-formatted stick often is not text this machine can read. Such a name was kept only as `to_string_lossy` left it, replacement characters and all, and every path built from it named a file that was not there: the entry listed with an empty Name column, and viewing, editing, entering, renaming, copying, moving and deleting all answered "No such file or directory". Entries now carry the name the filesystem gave, which every operation is built from, and the name shown falls back to a lossy reading of it rather than to nothing
- 🛡️ **A file name can no longer drive your terminal** - names went to the screen as they were, and a name can hold anything but `/` and NUL. One carrying an escape sequence recoloured the display and shifted every column after it; one holding a tab moved the cursor and let the row beneath bleed through. Control characters in a name are now drawn as dots, as the viewer has always drawn them in a file's contents, wherever a name appears: the rows, the detail lines, the preview, the titles, the path bar and every popup
- 🔄 **The preview and the detail lines follow a file that changes under the cursor** - both held what they gathered until the cursor moved to something else, so a file saved in the editor, written over by a copy or changed by another program went on showing its old size, timestamp and first lines while the panel beside them showed the new ones. A reread now gathers both again

---

## [0.19.0] - 2026-09-29

### ✨ Added
- 🔎 **Two lines of detail under the panels**, in the space the F-key labels leave empty - the whole name however long the column had to clip it, the exact byte count with its thousands marked off rather than a rounded "9 MiB", the timestamp down to the second, `owner:group`, the permission bits, and where a symlink points, which was shown nowhere before. Gathered when the cursor moves rather than while drawing, so an unresponsive mount cannot hold up a frame
- 📄 **Page Up and Page Down step through a folder's pictures** from inside the viewer, wrapping round at either end. Anything that is not a picture is stepped over, and what counts as one is settled by reading each file's header rather than by its name
- ⚡ **The pictures either side are read ahead** while one is open, so stepping through a folder does not stop to decode each one - a 27-megapixel photograph took about 50 ms to open and now arrives already decoded. The one just left is kept as it is. F11's new **Read pictures ahead** turns it off; on by default
- 🖱️ **Drag a picture about with the mouse** in the viewer - it follows the pointer the way a sheet of paper follows a finger, moving both ways at once, which the arrow keys cannot. Each drag is measured from where the press landed, so a long one cannot creep from rounding

### 🐛 Fixed
- 💿 **Removable drives mounted under `/run/media` now appear** in the drive strip. udisks2 puts a USB stick there, and the filter that keeps the kernel's own mounts out of the strip was throwing that whole path away with them
- ✏️ **F2 scrolls the rename field to keep the cursor in view** - typing or arrowing past the right edge of a long name left the cursor somewhere off the end of the box, so you were editing where you could not see

---

## [0.18.1] - 2026-09-29

### 🐛 Fixed
- 💾 **Overwriting a file no longer destroys it when the copy does not finish** - the copy wrote straight over the file it was replacing, so it was truncated the moment it began, and cancelling or running out of disk then removed what was left. A 11 MB file replaced by a 3 GB one and cancelled a quarter of a second in was simply gone, leaving neither the old nor the new. The bytes now go to a temporary beside it and a rename puts them in place at the end, so what is there is either the old file or the new one and never a half of either

### 🛠️ Changed
- 🏷️ **Release builds are pinned to fixed runner images** rather than the `-latest` labels, which move on their own - `ubuntu-latest` becomes Ubuntu 26 between 19 October and 19 November 2026. A Linux binary asks for the glibc of whatever built it, so an image moving underneath would quietly raise the minimum glibc for everyone downloading a release. The pins are what the labels point at today, so nothing about the builds changes

---

## [0.18.0] - 2026-09-29

### ✨ Added
- 🎨 **Coloured backgrounds behind image characters** - each cell now sits on its own colour rather than the terminal's, so the dark parts of a picture keep their colour instead of losing it through the gaps in the glyphs. Measured against the colour each cell ought to show, the error drops by about 80% on a photograph. The character is lifted off its own background - lighter on a dark cell, darker on a bright one - so it stays legible either way
- ⚙️ **Image backgrounds** under F11, on by default. Off sends less to the terminal, which is worth having over a slow link: with the theme painting its background the difference is about 16% of a frame, and about 56% when it is not, since nothing is sending a background per run in that case

---

## [0.17.0] - 2026-09-28

### ✨ Added
- ♻️ **Overwriting on copy and move** - a name already taken at the destination no longer stops the transfer outright. F5 and F6 ask first, naming what is in the way: yes replaces files and merges directories, replacing only what clashes inside them. F11's new **When destination exists** makes that Overwrite without asking, or Refuse as before
  - 🛡️ Refused whatever the setting: a file in place of a directory or the other way round, which would throw a tree away, and an item onto itself, which overwriting would empty before reading it
  - 🔗 A link at the destination is replaced, never written through into whatever it points at, and a read-only file in the way is replaced as `cp -f` would

### 🐛 Fixed
- 📏 **Saving in the editor updates the size the panels show** - rewriting a file leaves its directory's modification time alone, so the refresh that watches for changes never reread it, and the old size stayed until something else changed there

---

## [0.16.1] - 2026-09-28

### 🐛 Fixed
- 💥 **The editor no longer crashes after Ctrl+A and a delete** in a file longer than the screen - the scroll stayed at the end of what was now one line. The view also follows the cursor after a long paste, an undo or a redo, instead of leaving it off screen
- 🧊 **Pipes and devices no longer freeze the app** - with the preview on, passing the cursor over a named pipe hung fm84 for good, and F3 and F4 did the same; F3 on `/dev/zero` read until memory ran out. Only regular files are opened now, and copying a pipe or a device is refused rather than left stuck where Esc could not reach it
- 💾 **A failed save in the editor can be dismissed** - Esc went to the save prompt hidden behind the error, leaving discarding as the only way out. Esc or Enter now close the error and return to the edits, and answering the prompt with Y keeps the editor open when the save fails
- ✂️ **A copy that fails partway removes its partial file**, as a cancelled one already did, rather than leaving a truncated file that looks finished
- 📛 **Rename and create take a plain name** - `../x` or `sub/x` renamed or created in another directory
- 🔤 **A rename that only changes case** works on case-insensitive filesystems, where "readme" to "README" was refused as already existing
- 🚚 **A move falls back to copying only across filesystems** - error 17, taken for Windows' cross-device error, is "already exists" on Linux and macOS
- ↩️ **Keys that change nothing keep the redo history** - Backspace at the start, Delete at the end or Ctrl+X with nothing selected no longer add an empty undo step and clear redo
- 📂 **Directory sizes are forgotten after a copy, move or delete** instead of showing what a directory held before; a renamed directory keeps its size
- 🔐 **Copies keep their permissions**, so a script or a program stays executable - where the filesystem cannot hold them, as on exFAT, the copy still goes ahead

---

## [0.16.0] - 2026-09-28

### ✨ Added
- 🎨 **Eleven more themes** - Dracula, Monokai, Nord, Gruvbox Dark, Solarized Dark, Tokyo Night and Catppuccin Mocha, and four light ones: Solarized Light, Gruvbox Light, Catppuccin Latte and GitHub Light, each from its scheme's published palette
- 🖌️ **Themes paint their own background** - behind the panels, the popups and everything else, with a gutter to match in the viewer and the editor. F11's new **Background** row puts the terminal's back, for a transparent or custom one; a light theme needs its own
- 🌗 **Light themes turn the rest round** - syntax highlighting takes a light scheme (Solarized's own for Solarized, InspiredGitHub or base16-ocean light otherwise), extension colours darken, and pictures in the viewer draw dark ink on the light background instead of bright on dark
- 🧪 **Every theme is checked for contrast** - a test holds file names, directories, headings and the selected row's text to at least 3:1 against what they sit on, and every extension colour against every background

### 🛠️ Changed
- 🌌 **Synthwave, Outrun, Vaporwave and High contrast** now paint a background too - black for Synthwave and High contrast - where before they drew on the terminal's. Set **Background** to Terminal for the old look
- 💗 **Vaporwave's rename highlight darkened**, where the text on it was too faint; **extension colours** are a shade lighter on dark backgrounds, so the blues still read on Nord's
- 🖼️ **Transparent parts of a picture** are left blank, the viewer showing through, on light and dark backgrounds alike

---

## [0.15.0] - 2026-09-28

### ✨ Added
- ⚙️ **Options under F11** - what was an "Under construction" placeholder is now a list, grouped under Panels, Behaviour, Appearance and Viewer and editor, that you move through with the arrows and change with Enter, Space or Left/Right, saved as you go to `~/.config/fm84/config` (`$XDG_CONFIG_HOME`, or `%APPDATA%` on Windows). The file is plain `key = value` lines, and a line that makes no sense leaves that setting at its default rather than stopping fm84 from starting
  - 🙈 **Show hidden files** - dotfiles, or the hidden attribute on Windows
  - 🔃 **Sort by** Name, Extension, Size or Modified, ascending or descending, with the name settling ties. Extension ascending is the default, which is the order fm84 always used
  - 📁 **Directories first** - on, as always, or off to mix them in among the files
  - 🔠 **Case-sensitive sort** - off, as always, or on to put `README` before `apple`
  - 🧱 **Ext, Size, Modified and Attributes columns** - each can be turned off, leaving Name the room. With no Ext column, Name shows the whole file name, so `Cargo.lock` and `Cargo.toml` no longer read the same - which also covers a panel too narrow for it
  - 📅 **Date format** - `dd/mm/yy` as before, `yyyy-mm-dd`, or relative (`3 h ago`). Dates are now written out as they are drawn, so a relative one keeps up without a reload, and the Modified column sizes itself to the format
  - 📏 **Size units** - KiB (1024), as before, or kB (1000), everywhere a size appears
  - ✅ **Confirm copy and move** - off sends F5 and F6 straight to the transfer; the checks for an existing destination and for copying a directory into itself still run
  - 📝 **Editor (F4)** - an external editor, handed the terminal until it exits, after which both panels are reread. `{}` stands for the file, which otherwise goes last. Left empty, the built-in editor opens as before
  - 📍 **Remember directories** - reopen both panels where they were at the last quit, kept in `session` beside the config. A directory that has gone since opens its nearest surviving parent
  - 👁️ **Preview on startup** - start with F12's preview open
  - 🕐 **Clock** - 24-hour as before, 12-hour, or off
  - 🗑️ **Confirm delete** - off sends F8 straight to the delete
  - 🔣 **Icons** - Nerd Font, Nerd Font Mono, or Plain. Mono drops the blank cell each drive icon keeps for a wide glyph, which in a Mono font would push it off centre; Plain uses letters and `/` for a terminal with no Nerd Font at all
  - 💻 **Terminal (F9)** - a command of your own, split on spaces, with `{}` standing for the directory. Left empty, the terminal is picked as before
  - 🎨 **Theme** - Synthwave, as it always was, or Outrun (orange and hot pink), Vaporwave (pastels) or High contrast. It changes on the spot, behind the dialog
  - ⇥ **Tab width** - 2, 4 or 8, wherever tabs are expanded: the viewer, the editor, where a click lands in it, and the preview
  - 📊 **Line numbers** - off hides the gutter in the viewer and the editor, and clicks in the editor still land on the character under the pointer
  - 🌈 **Highlight files up to** 256 KiB, 512 KiB (the old fixed limit) or 2 MiB, or Off for plain text always
  - ❓ **Ask before opening over** 16, 64 (the old fixed limit) or 256 MiB
  - 🖼️ **Images open as** Fit, as before, or Fill
  - 📜 **The list scrolls** when the terminal is too short for all of it, keeping the highlighted row in view

---

## [0.14.2] - 2026-09-28

### 🛠️ Changed
- 💿 **The drive a panel is on sits in a block of colour** rather than brackets - drawn like the row under a panel's cursor, cyan on the inactive selection colour, turning to the active selection colour while that panel is choosing. The whole block is clickable, and every icon holds the same width open, so switching drives moves nothing but the block

### 🐛 Fixed
- 💿 **Drive icons sit centred** - Nerd Font glyphs draw two cells wide while counting as one, so each icon now keeps a blank cell after it to spill into rather than sitting half a cell to the right

---

## [0.14.1] - 2026-09-28

### ✨ Added
- ⌨️ **Home and End while typing a name** - in the rename box and the create box, which had arrows, Backspace and Delete but no way to reach either end in one go

### 🛠️ Changed
- 💿 **The drive a panel is on is bracketed** - `[ icon ]` rather than colour alone, so it reads at a glance and without relying on the palette. The brackets take room that every other icon holds open, so switching drives moves nothing but the brackets, and the whole bracketed cell is clickable
- 🖼️ **Screenshots sit in a grid** in the README rather than one above another

---

## [0.14.0] - 2026-09-25

### ✨ Added
- 🗑️ **Progress while deleting** - counted in entries removed rather than bytes, since deleting is about how many there are and not how big they are. Esc stops it, leaving whatever it had not reached; a large tree on a slow disk no longer holds the whole app still
- 🚪 **A way out of an operation that will not finish** - F10 during one offers to leave and a second F10 takes it. Cancelling is only noticed between entries, so a transfer stuck writing to a disk that has stopped answering would otherwise trap the app with no way out at all. The first press changes nothing about the operation itself: Esc is still what stops it

### 🐛 Fixed
- ♻️ **Copying a directory into itself** - the destination is created before the source is read, so the copy found it, descended into what it was writing, and went on until the path outgrew PATH_MAX. A 1 MiB directory became 1017 MiB across 1018 levels in about a second; large enough and it would have filled the disk. It is refused now, the way `cp` refuses it
- ⌨️ **Popups hiding the line that says which key to press** - placing each line with a deeper margin cost two rows apiece, and once a popup was shorter than that the last line was handed nowhere to draw and silently vanished. On a 24-row terminal that meant Delete asked "Delete 3 items?" with nothing on screen saying that Y confirms. Create needed 56 rows before its line appeared
- 👻 **Selections coming back on a file that only shares a name** - a selection is keyed by name so it survives a re-sort, but the name stayed behind when the file went, invisible until something else took it. That file was then selected without the user ever picking it, and since a selection is used *instead of* the cursor, one such name quietly redirected the next copy, move or delete

---

## [0.13.0] - 2026-09-25

### ✨ Added
- 📊 **Progress for copying and moving** - a bar with the current file, bytes done, total and transfer rate; Esc cancels and the half-written file is cleaned up, while everything already finished stays. The transfer runs off the interface thread, so a slow or stalled disk cannot freeze the display, and a copy that finishes at once never flashes a popup on the way past
- 🔍 **Zoom in the Viewer** - `+` and `-` scale a picture from a quarter of the fitted size up to four times it, in round steps shown on the status bar. Whatever is in the middle of the view stays in the middle, so zooming in on a detail keeps it in sight. `F` returns to a plain Fit or Fill
- 🖱️ **Clickable drive icons** - a click on the strip sends that panel to the mount and moves the focus there, alongside Alt+F1 and Alt+F2

### 🛠️ Changed
- ❓ **A picture is weighed by its pixels, not its file size** - the two part company entirely, and a 410 KB PNG that unpacks to 549 MiB now asks first. The dimensions are read from the header, without decoding a pixel
- 📐 **Fit fits at any shape** - a picture more than twice as tall as the Viewer per column of its width used to hand Fit something it could not show whole, needing ten screens of scrolling. It is squashed into the Viewer instead; at that ratio it is a single column of colour with no shape left to distort
- ⚡ **Filling an extreme aspect ratio stays quick** - a one-pixel-wide strip covering the pane meant a drawing 102,400 rows tall, half a second to build and 160 MB to hold, and again on every resize. The overflow is now held to a few screens each way

### 🐛 Fixed
- 🖱️ **The mouse no longer reaches what is behind a popup** - clicks and the scroll wheel moved the panels under every dialog, so a panel could be scrolled out from under the question being asked about it

---

## [0.12.1] - 2026-09-24

### 🛠️ Changed
- 🎨 **Lighter image frames** - colours are rounded to 32 levels per channel so neighbouring characters share one escape sequence, cutting a full-screen image from about 170 KB of terminal output to 110 KB; scrolling a filled image is quicker, most of all over SSH
- ⚡ **Dependencies are optimised in debug builds** - unoptimised, image decoding ran 10-30x slower, so `cargo run` took about half a second to open a photo; the first debug build takes longer, and release builds are unchanged

---

## [0.12.0] - 2026-09-24

### ✨ Added
- 🖼️ **Images in the Viewer** - PNG, JPEG, GIF, WebP and BMP drawn as ASCII art, each character coloured by its pixel; the format is detected from the content rather than the extension, and anything that fails to decode still opens in hex
- 🔁 **`X` cycles Image, Text and Hex** for images, and Text and Hex for everything else as before
- 📐 **Fit and fill** - `F` switches an image between fitting whole and centred in the Viewer, the default, and filling it with the overflow scrolled; redrawn whenever the terminal is resized
- 💿 **Drive switcher** - Alt+F1 and Alt+F2 (or Ctrl+F1/F2, since window managers often take Alt) pick a mount for the left or right panel from a strip of drive icons; arrows move, Enter jumps, Esc cancels
- 🔌 **Removable and optical mounts** are recognised on Linux and get their own icons
- 📄 **Shift+F4 creates an empty file**, refusing if anything already has that name
- ↪️ **Redo in the Editor** - Ctrl+Y or Ctrl+Shift+Z
- 🖱️ **Mouse selection** - drag to select in the Editor and the Viewer; Ctrl+C copies from the Viewer

### 🛠️ Changed
- 🚫 **Refuses to start without a terminal** - launched from a desktop entry, it now explains how to run it instead of failing with a bare `ENXIO`
- 🧹 **Switching the Viewer mode clears the selection**, which pointed at different content in the new mode

---

## [0.11.0] - 2026-09-23

### ✨ Added
- ✂️ **Selection in the Editor** - Shift with any cursor key extends a selection, Ctrl+A takes the lot; the selection is drawn over the syntax colours rather than replacing them
- 📋 **Cut, copy and paste** - Ctrl+X/C/V, plus the Ctrl+Insert, Shift+Insert and Shift+Delete aliases; typing, Backspace and Delete all replace a selection
- 🌐 **System clipboard** - copies are offered to the terminal with OSC 52 and pastes arrive through bracketed paste, so the clipboard works over SSH without linking a platform clipboard library
- ↩️ **Undo** - Ctrl+Z, 200 steps, one step per action rather than per internal operation, restoring the cursor along with the text

### 🛠️ Changed
- 🎨 **The cursor line keeps its syntax colours** - it was previously redrawn from the raw text
- 🛡️ **Control characters are neutralised in the Editor too**, closing the same escape-sequence hole the Viewer had

---

## [0.10.0] - 2026-09-23

### ✨ Added
- 💽 **Disk usage per panel** - a five-cell meter plus used/total for each panel's filesystem on the status line; read on the refresh tick, never in the render path, so an unresponsive network mount can't freeze the UI
- 🔑 **Attributes column** - permissions as `ls -l` writes them, setuid, setgid and sticky bits included, from metadata the listing already holds
- 🔢 **Hex view in the Viewer** - F3 on a binary shows a `hexdump -C` instead of refusing; `X` toggles hex for any file, which also makes a BOM or CRLF endings visible in a text file
- 👁️ **F12 Preview** - the head of the cursor file in the opposite panel, following the cursor; capped at 64 KiB so it stays cheap while arrowing through large files
- ⚙️ **F11 Options** - placeholder popup, under construction

### 🛠️ Changed
- 📐 **Columns drop by priority** - Name, Ext, Size, Modified, Attributes; Name is never dropped and now takes the leftover width instead of being squeezed to two characters at 80 columns
- 🔡 **F-key bar drops whole labels** when the terminal is too narrow, rather than clipping one mid-word
- 📊 **Status bars drop whole segments** for the same reason, instead of overrunning the closing corner

### 🐛 Fixed
- 🛡️ **Control characters are neutralised in the Viewer** - a text file containing escape sequences could clear the screen and erase the frame around it
- 🍎 **Disk usage on Apple platforms** - `statvfs` reports block counts through a 32-bit `fsblkcnt_t` there, truncating past about 16 TiB; the native `statfs` is used instead
- 🚪 **F4's binary notice** closes with F4, and F3 no longer closes it - each key now closes only what it opened

---

## [0.9.0] - 2026-09-22

### ✨ Added
- 🔄 **Automatic refresh** - panels reread themselves when their directory changes on disk, checked once a second and suppressed while a dialog, Viewer or Editor is open
- ⌨️ **Ctrl+R** - reload both panels immediately
- 🧭 **Vanished directories** - a panel whose directory is deleted climbs to the nearest surviving parent instead of stopping on an error
- ❓ **Large file prompt** - F3/F4 on a file above 64 MiB asks before loading it rather than refusing or stalling
- 🛡️ **Panic safety** - raw mode, the alternate screen and the cursor are restored before a panic report prints, so a crash no longer leaves an unusable terminal

### 🛠️ Changed
- ⚡ **Incremental syntax highlighting** - an edit re-parses from the changed line instead of the whole file, with cached per-line parser state: a keystroke in a 50,000-line file went from ~2.7s to ~60µs
- 📏 **Highlighting skipped above 512 KiB** - large files open as plain text instead of pausing to parse
- 🔗 **Symlinked directories behave as directories** - listed as `<DIR>`, sorted with directories and enterable, while copy and delete still act on the link itself
- 📋 **Symlinks are copied as links**, matching `cp -r`, instead of having their targets copied
- 🗂️ **Selections are tracked by filename** rather than row index, so they keep pointing at the file you picked
- 🖱️ **Mouse hit-testing uses the rendered layout** instead of a second copy of the layout arithmetic

### 🐛 Fixed
- 💥 **Viewer crash on an empty file** - it claimed a line it did not hold
- 💥 **Crash on non-ASCII paths** - the path bar truncated on a byte offset, splitting multi-byte characters
- 💥 **Crash on F2 in an empty directory** - the cursor could point past the only row
- 📐 **Border alignment** - the path bar and status bars measure text in display columns, so accented and CJK paths no longer draw short
- 📝 **CRLF line endings are preserved** when saving; a one-character edit no longer rewrites every line
- ✏️ **Rename no longer silently overwrites** an existing file, and no longer offers to rename `..`
- 📦 **Copy and Move check every destination first** - a collision partway through no longer leaves half the items copied
- ♾️ **Copying a directory containing a link to its own ancestor** no longer recurses until the path limit
- 🪟 **Windows key handling** - each keypress registered twice, which made toggles cancel themselves out
- 🎹 **Ctrl and Alt chords** no longer type their plain character into a file, a filename or a confirmation prompt
- 🚪 **`q` no longer quits** - F10 does, and `q` works in quick search again
- 🙈 **F2, F7 and F9 no longer act behind an error or help popup**, where their dialogs were invisible but still committed
- ↔️ **Viewer horizontal scrolling stops** at the end of the longest line instead of scrolling into empty space
- ␀ **An empty rename name is treated as a cancel**

---

## [0.8.2] - 2026-02-13

### ✨ Added
- ↔️ **Horizontal scrolling in Viewer** - Left/Right arrow keys and mouse scroll wheel scroll content horizontally
- ↔️ **Horizontal auto-scroll in Editor** - viewport follows cursor past the right edge; Home key resets horizontal scroll
- 🖱️ **Mouse horizontal scroll** - ScrollLeft/ScrollRight events scroll content in Viewer and Editor
- 🖱️ **Mouse vertical scroll in Editor** - scroll wheel moves viewport without moving cursor; cursor position is preserved even when offscreen
- 🖱️ **Mouse click in Editor** - click anywhere in the content area to position cursor, accounting for scroll offsets and tab expansion

---

## [0.8.1] - 2026-02-13

### 🛠️ Changed
- **Eliminated O(N log N) stat syscalls during directory sort** - items are now built first with metadata, then sorted on pre-computed fields instead of calling `is_dir()` on each comparison
- **Single metadata call per directory entry** - previously called both `path.is_dir()` and `entry.metadata()` separately (two stat syscalls each); now one call provides `is_dir`, size, and modified time
- **Zero-copy file transfers on Linux** - replaced manual 64KB buffer loop with `io::copy` which uses `copy_file_range` in kernel space for File-to-File transfers
- **Faster directory size calculation** - uses `entry.file_type()` (readdir's `d_type` field) instead of stat syscall per entry
- **Pre-allocated vectors** throughout codebase to reduce heap reallocations
- **Removed unnecessary string clones** in directory listing and viewer
- **Idiomatic `&Path` signatures** instead of `&PathBuf` in public and internal APIs

---

## [0.8.0] - 2026-02-13

### ✨ Added
- 🗂️ **Multi-select for F5 Copy, F6 Move, F8 Delete** - operations now work on all selected items when a selection exists, falling back to the cursor item when nothing is selected
- ⌨️ **Delete key** - triggers delete (same as F8) in file panels, forward-delete in Rename/Create dialogs
- 📊 **Panel status bar** - bottom bar shows selected/total file count and selected/total size for each panel
- 🎨 **Active/inactive status styling** - active panel stats use title color, inactive uses dimmed color

### 🛠️ Changed
- 🔧 **Code optimization** - extracted `TextInput` struct to deduplicate rename/create input logic, pre-computed UI styles as constants, unified copy/move popup rendering, extracted shared helpers

---

## [0.7.0] - 2026-02-10

### ✨ Added
- 🚀 **Open files with default program** - Enter key and double-click on files opens them with the OS default application (`xdg-open`, `open`, `start`)

### 🛠️ Changed
- 🎨 **Syntax detection by extension** - Editor syntax highlighting now uses `find_syntax_by_extension` for more reliable language detection

---

## [0.6.0] - 2026-02-10

### ✨ Added
- 🕐 **Modified column** - both panels now display last modification time in `DD/MM/YY HH:MM` format

---

## [0.5.4] - 2026-02-10

### ✨ Added
- ⌨️ **Insert key selection** - Insert key toggles file selection like Space, without calculating directory size

---

## [0.5.3] - 2026-02-10

### 🛠️ Fixed
- 🖥️ **Small terminal crash** - program no longer crashes when terminal is resized too small
- 🔄 **No wrap navigation** - Up/Down keys and mouse scroll no longer loop through the file list
- 📐 **Help popup justified** - F1 Help lines are now uniform width

---

## [0.5.2] - 2026-02-10

### 🛠️ Changed
- 🎨 **Updated logo** - new ASCII art logo in README
- 📸 **Updated screenshot** - refreshed main screenshot

---

## [0.5.1] - 2026-02-10

### 🛠️ Fixed
- 💻 **Detached terminal process** - F9 Terminal now spawns in its own process group, survives FM84 exit
- 🔇 **Suppressed terminal output** - spawned terminal emulators no longer leak log messages to FM84

---

## [0.5.0] - 2026-02-10

### ✨ Added
- 🖼️ **Viewer/Editor borders** - F3 Viewer and F4 Editor now render with bordered frames and title bars
- 🎨 **Editor syntax highlighting** - F4 Editor uses syntax highlighting with live re-highlighting on edits
- 💾 **Unsaved changes prompt** - closing F4 Editor with unsaved changes shows a Save/Discard/Cancel dialog
- 🖱️ **Mouse scroll in Viewer/Editor** - scroll wheel navigates content in F3 Viewer and F4 Editor

### 🛠️ Changed
- 👁️ **F3 Viewer** no longer uses syntax highlighting (plain text for faster viewing)
- 📂 **Directory sizes persist** - calculated directory sizes stay visible after deselecting
- 🎨 **Inactive panel path dimmed** - inactive panel's file path shown in a darker color

---

## [0.4.0] - 2026-02-08

### ✨ Added
- 💻 **F9 Terminal** - open external terminal window in current directory
  - Uses `$TERMINAL` env var, falls back to common terminal emulators

### 🛠️ Changed
- Version constant now reads from `Cargo.toml` at compile time (`env!("CARGO_PKG_VERSION")`)

---

## [0.3.2] - 2026-02-08

### 🛠️ Changed
- Display version number in title bar
- Updated screenshot

---

## [0.3.1] - 2026-02-07

### ✨ Added
- 📦 **F6 Move** - move files and directories to the other panel
  - Cross-filesystem support (copy + delete fallback)
- 🖱️ **Double-click** - open directories or view files with double-click
- ✅ **Multiple selection** - select multiple files for batch operations
- 📏 **Directory size** - show calculated size for selected directories
- 🎨 **File type colors** - files colored by extension for easy visual distinction
- 📂 **Sort by extension** - files ordered by extension by default

### 🛠️ Fixed
- Cross-filesystem copy/move operations
- Error handling on directory size calculation
- Rename click behavior
- Panel click behavior

---

## [0.2.0] - 2025-02-07

### ✨ Added
- 📋 **F5 Copy** - copy files and directories to the other panel
  - Recursive directory copying
  - Confirmation dialog with destination path
  - Duplicate detection

---

## [0.1.1] - 2025-02-07

### 🛠️ Fixed
- Cross-platform compatibility for Windows builds

---

## [0.1.0] - 2025-02-07

### ✨ Added
- 📁 **Dual-pane file manager** - navigate with style
- ⌨️ **Keyboard navigation** - Arrow keys, Home/End, PageUp/PageDown
- 🔀 **Tab switching** - flip between panels like cassettes
- ↩️ **Enter/Backspace** - dive into directories, ascend to parent
- 🔍 **Quick search** - type-ahead filtering with Up/Down navigation
- 💡 **F1 Help** - in-app help popup
- ✏️ **F2 Rename** - rename files and folders
- 👁️ **F3 View** - file viewer with syntax highlighting
  - Support for Rust, Python, JS, TS, JSON, TOML, YAML, Markdown, Shell, C/C++, HTML, CSS
  - Line numbers in gutter
  - Binary file detection
- 📝 **F4 Edit** - built-in text editor
  - Full cursor navigation
  - Insert, delete, backspace
  - F2/Ctrl+S to save
  - Modified indicator
- 📂 **F7 Create** - create new directories
- 🗑️ **F8 Delete** - delete files and folders with confirmation
- 🚪 **F10 Quit** - exit to the void
- 🎨 **Synthwave aesthetic** - violet borders, purple selections, magenta directories
- 🕐 **Live clock** - retro vibes in the header
- 📀 **GitHub Actions release workflow** - cross-platform binaries

---

<p align="center">
  <code>▀▄▀▄ SYNTHWAVE FOREVER ▄▀▄▀</code>
</p>
