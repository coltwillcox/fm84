# 🎹 FM84 - Keys

Every key, by where it works. [USAGE.md](USAGE.md) says what each does in full; F1 lists them inside fm84.

## 🗂️ Panels

| Key | Action |
|-----|--------|
| `↑` `↓` `←` `→` | Navigate; in the brief view `←` `→` go a column across |
| `Home` / `End` | Jump to first / last item |
| `PageUp` / `PageDown` | Page navigation; in the brief view, every column shown |
| `Tab` | Switch panels |
| `Enter` | Open directory, go into an archive, or open a file |
| `Shift+Enter` / `Ctrl+O` | Open as the system would, or with the program set for the extension (an archive too) |
| `Alt+O` | Open with: pick a program (`E` edits your own) |
| `Backspace` | Go to parent directory |
| `Ctrl+←` / `Ctrl+→` | Open the directory under the cursor in the left / right panel |
| `Ctrl+U` | Swap the panels |
| `Alt+I` | Same directory in the other panel |
| `Ctrl+L` | Go to a path (`Tab` completes a name; or click the path) |
| `Ctrl+P` / `Ctrl+Shift+P` | Command palette: every action with its key, narrowed by words typed (`Enter` runs it) |
| `Alt+←` / `Alt+→` | Back / forward through where the tab has been |
| `Alt+↓` | Every directory visited, across the tabs (type to narrow, `Enter` go) |
| `Alt+J` | Jump to a directory gone to before, most used lately first (type a few letters, `Enter` go) |
| `Ctrl+D` | Bookmarks (`A` add, `D` remove, `Enter` or `1`…`9` go) |
| `Alt+F1` / `Alt+F2` | Choose a drive for the left / right panel (Ctrl works too, or click an icon) |
| `Ctrl+T` / `Ctrl+W` | New tab / close tab |
| `Ctrl+PgUp` / `Ctrl+PgDn` | Previous / next tab |
| `Alt+1`…`Alt+9` | Go to tab 1…8, or the last |
| `[a-z0-9]` | Quick search |
| `Ctrl+S` | Filter the panel by a pattern, as it is typed (`Esc` puts back the one there was) |
| `Ctrl+B` | Flat view: every file under the directory in one list; again to go back |
| `Alt+F12` | Brief view: names alone, in as many columns as fit; again for the full one. Kept for each panel |
| `Ctrl+E` | The names as text in the editor: edit a line to rename, delete it to delete, duplicate it to copy; saving shows the plan (`Enter` runs it, `Esc` back to the lines) |
| `Ctrl+Z` | Undo the last rename, copy, move or move to the trash |
| `Esc` | Clear search / close dialogs, the Viewer and the Editor / stop directory sizing / stop waiting on a directory that has not answered |
| `Ctrl+R` | Reload both panels |
| `Ctrl+F3` / `Ctrl+F4` / `Ctrl+F5` / `Ctrl+F6` | Sort by name / extension / date / size, again to reverse (or click a heading) |

## ✅ Selection

| Key | Action |
|-----|--------|
| `Space` / `Insert` | Select/deselect file |
| `+` / `-` | Select / deselect by pattern |
| `*` | Invert the selection of files |
| `Alt+*` | Invert the selection of files and directories |
| `Alt+Shift+Enter` / `Alt+Enter` | Size every directory in the panel, and map the space each entry takes |
| `Alt+U` | The space map as a screen of blocks by size |
| `Ctrl+C` / `Alt+C` | Copy full paths / names to the clipboard |
| `Ctrl+V` | Paste the clipboard as a new file in the panel's directory: a picture as itself, text as a `.txt` |
| `Alt+B` | Put what is chosen on the mixtape playing; on a tape shown, take it off |
| `Alt+Shift+B` | List the mixtapes; with one shown, go back |

## 📝 File operations

| Key | Action |
|-----|--------|
| `F1` | Help |
| `F2` | Rename; with a selection, rename them all by a pattern - a `/` in it sorts them into folders |
| `Shift+F2` | Compare directories: select what differs in each panel |
| `F3` | View file |
| `F4` | Edit file (built-in, or the editor set under F11) |
| `Shift+F4` | Create empty file |
| `F5` | Copy (to the other panel, or wherever the dialog is told - into an archive too); on a `.001`, join the pieces back |
| `F6` | Move (to the other panel, or wherever the dialog is told - into an archive too) |
| `Alt+F5` / `Ctrl+Shift+F5` | Make a symbolic link (in the other panel, or wherever the dialog is told; `Tab` for a hard link) |
| `F7` | Create directory (inside an archive too) |
| `F8` / `Delete` | Move to trash (selected items or cursor item); inside an archive, delete, asked first |
| `Shift+F8` / `Shift+Delete` | Delete permanently |
| `F9` | Open terminal (the one set under F11, if any) |
| `F10` | Quit (twice during an operation; asks first about unsaved edits) |
| `Shift+F10` | Quit, leaving `cd84` in the directory it started from |
| `Alt+F10` | The panel as its drive's directory tree; again to go back |
| `F11` | Options - panels, behaviour, appearance, viewer and editor |
| `F12` | Preview cursor file in other panel |
| `=` / `Shift+F3` | Compare two files side by side |
| `Alt+A` | Change permissions, owner, group and modified time |
| `Alt+F7` / `Ctrl+F7` | Find files by name, content or regex, size and date (`F` on the results feeds them to the panel) |
| `Alt+S` | Synchronize the panels' directories (`→` `←` copy, `Del` delete, `Space` leave, `>` `<` mirror, `R` reset, `Enter` run) |
| `Alt+F9` / `Ctrl+F9` | Extract the whole of an archive |
| `Alt+P` | Pack what is chosen into an archive (`Tab` changes the format; `↑` `↓` the level, one archive for each, delete what went in, leave out, password, and `Space` / `←` `→` change them) |
| `Alt+L` | Lock what is chosen with a password, in the age format, or open `.age` files again (`↑` `↓` / `Tab` between the directory and the password) |
| `Alt+H` | Checksums of what is chosen (`Tab` / `Shift+Tab` the algorithm, `C` copies, `Enter` writes), or check a checksum file |
| `Alt+M` | User menu: run commands of your own (`E` edits them) |
| `Alt+D` | Find duplicate files, fed to the panel with all but one of each selected |
| `Alt+R` | Dossier: the directory summed up (`↑` `↓` scroll, `Esc` close) |
| `Alt+Shift+G` | Ghost hunt: the files nobody has touched in two years, fed to the panel faded |
| `Alt+Shift+I` | Impostor hunt: the files not what their names say, fed to the panel masked, most alarming first |
| `Alt+Q` | Share what is chosen with a phone, by a QR code |
| `Alt+Shift+Q` | Take files a phone sends, into the panel's directory |
| `Alt+V` | The clipboard with a phone, both ways |
| `Alt+W` | A phone as fm84's remote; again, its code |
| `Alt+N` | Send what is chosen to another fm84 on the network (null modem) |
| `Alt+Shift+N` | Listen for another fm84 to send into the panel's directory |
| `Alt+T` | The trash as a folder; again to go back |
| `Alt+G` | Git on what is chosen: `S` stage, `U` unstage, `D` discard changes (asks first), `C` compare with HEAD, `R` open a revision as a folder |

## 📼 Mixtapes (Alt+Shift+B)

| Key | Action |
|-----|--------|
| `Enter` / `1`…`9` | Show the tape in the panel, all of it selected, and play it |
| `Space` | Play the tape, for Alt+B to add to |
| `N` / `Insert` | A new tape (type its name, `Enter`) |
| `R` / `F2` | Rename the tape |
| `D` / `Delete` | Remove the tape - never its files |
| `Esc` / `Alt+Shift+B` | Close |

## 🗑️ The trash (Alt+T)

| Key | Action |
|-----|--------|
| `F3` / `F5` | View / copy out, as from an archive |
| `F6` / `Enter` on a file | Put back where it came from |
| `F8` | Delete for good, asked first |
| `Alt+T` | Back where the panel was |

## 📱 The phone and the network (Alt+Q, Alt+Shift+Q, Alt+V, Alt+W, Alt+N, Alt+Shift+N)

| Key | Action |
|-----|--------|
| `Tab` / `Shift+Tab` | The code for another of the machine's addresses |
| `Esc` | Stop sharing, receiving or listening; on Alt+W's code, put it away - the remote goes on |
| `S` | On Alt+W's code, stop the remote |
| `Y` / `Enter`, `N` / `Esc` | Accept / refuse another fm84 asking to send (Alt+Shift+N) |
| `↑` / `↓`, `Enter` | Choose the fm84 to send to, and send (Alt+N) |

On the phone, Alt+W's pad: `▲` `▼` `◀` `▶` the arrows, `PgUp` / `PgDn`, `Home` / `End`, `OK` Enter, `Back` Backspace, `View` F3, `Panel` Tab, and `Esc`. A tap on an entry puts the cursor there; a tap on the one it is on opens it.

## 🌳 Directory tree (Alt+F10)

| Key | Action |
|-----|--------|
| `↑` `↓`, `PageUp` / `PageDown`, `Home` / `End` | Move |
| `→` / `+` | Open the directory, or go into it when it is open |
| `←` / `-` | Close it, or go up to the one it is in |
| `*` | Open everything below (a job; `Esc` stops it) |
| `Enter` | Send the other panel there |
| Typing | Go to the first directory on show starting with it (`↑` `↓` the others, `Esc` stop) |
| `F5` / `F6` / `F7` / `F8` | Copy / move to the other panel, make a directory inside, delete |
| `Esc` / `Alt+F10` | Back to the files, in the directory under the cursor |

## 🧱 Space map (Alt+U)

| Key | Action |
|-----|--------|
| `↑` `↓` `←` `→` | To the block that way |
| `Enter` | Into the directory, mapped in its turn; on a file, back to the panel on it |
| `Backspace` | Up a directory |
| `Esc` | Back to the panel, its cursor on the block chosen |
| Click | Choose a block; on the one chosen, `Enter` |

## 🌿 Opening a revision (Alt+G, R)

| Key | Action |
|-----|--------|
| Typing | Narrow the branches, tags, stashes and commits to those whose name or subject has each word |
| `↑` / `↓`, `PageUp` / `PageDown` | Choose |
| `Enter` | Open the one chosen as a read-only folder; with nothing listed, the revision as typed |
| `Esc` | Close |

## ⚙️ Options (F11)

| Key | Action |
|-----|--------|
| `↑` / `↓` | Move |
| `PageUp` / `PageDown` | A page up / down |
| `Home` / `End` | The first / the last option |
| `Enter` / `Space` / `→` | Change the option, or start typing into it |
| `←` | Change it the other way |
| `E` | On Info, edit the commands; on Theme, the file colours |
| `Esc` / `F11` | Close |

## 🎛️ Command palette (Ctrl+P)

| Key | Action |
|-----|--------|
| Type | Narrow to the actions with every word typed |
| `↑` / `↓` | Move |
| `PageUp` / `PageDown` | Ten at a time |
| `Enter` | Run the one chosen, as its key would |
| `Esc` | Close |

## 💾 POST screen

| Key | Action |
|-----|--------|
| `Del` | Go to the options, as to SETUP |
| Any other key, or a click | Skip to the panels |

## ⏳ While a job runs

| Key | Action |
|-----|--------|
| `Esc` | Cancel a running copy, move or delete |
| `Y` / `N` / `K` | Overwrite / skip / keep both, when a file is already there |
| `A` / `S` / `B` / `O` | Overwrite all / skip all / keep both all / overwrite all older |
| `R` / `S` / `A` | Retry / skip / skip all, when an entry fails |
| `R` / `C` | Check again / go on anyway, when the target has not the room |
| `P` / `S` | Split into pieces / skip, a file too big for where it goes in one |
| `D` | Delete permanently, when the trash will not take an entry |

## ⌨️ Text fields (rename, paths, Find, every dialog)

| Key | Action |
|-----|--------|
| `Shift`+`←` `→` `Home` `End` | Select text |
| `Ctrl+A` | Select all |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | Cut / copy / paste - never copied out of a password |

Typing, `Backspace`, `Delete` and a paste replace what is selected.

## 🎨 Viewer

| Key | Action |
|-----|--------|
| `X` | Toggle hex view; cycle Image, Text, Hex for images, and Wave, Text, Hex for sounds |
| `F` | Fit or fill an image; on text, follow the file as it grows (scrolling up stops it) |
| `+` / `-` | Zoom an image in or out |
| `W` | Wrap long lines, or scroll them sideways |
| `PageUp` / `PageDown` | Previous / next picture in the folder |
| `Alt+Left` / `Alt+Right` | The file as the commit before / after had it; past the newest, as it is now |
| `Drag` | Move a picture about |
| `Ctrl+C` | Copy selection |

## ✍️ Editor

| Key | Action |
|-----|--------|
| `Shift`+arrows | Select text |
| `Ctrl+A` | Select all |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | Cut / copy / paste |
| `Ctrl+Z` | Undo |
| `Ctrl+Y` / `Ctrl+Shift+Z` | Redo |
| `F2` / `Ctrl+S` | Save |
| `Ctrl+R` / `F4` | Replace (`Y` replace, `N` skip, `A` replace all) |
| `Tab` / `Shift+Tab` | Indent / unindent the selected lines |
| `Ctrl+/` / `Ctrl+_` / `Ctrl+7` | Comment or uncomment the selected lines |
| `O` / `R` | Overwrite / reload, when the file changed on disk since it was opened |

## 🔢 Hex editor (F4 on a binary)

| Key | Action |
|-----|--------|
| `0`-`9` `A`-`F` | Overwrite the byte's digits, then on to the next byte |
| `Tab` | Between the hex digits and the characters, where a key types its own byte |
| Arrows / `PageUp` / `PageDown` | A byte, a row, a screen |
| `Home` / `End` | Start / end of the row |
| `Ctrl+Home` / `Ctrl+End` | Start / end of the file |
| `Ctrl+G` | Go to an offset: decimal, `0x1f` or `1fh` |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo a byte |
| `F2` / `Ctrl+S` | Save |
| Click | The byte under the pointer, in either column |

## 🔎 Viewer and Editor

| Key | Action |
|-----|--------|
| `Ctrl+F` | Find |
| `F3` / `Shift+F3` | Next / previous match |
| `Alt+R` | Text or regular expression, in the Find and Replace prompts |
| `Ctrl+G` | Go to line |
| `Alt+]` / `Alt+[` | Next / previous change against git's HEAD, in the gutter (`Alt+↓` / `Alt+↑` too, for a terminal that cannot send `Alt+[`) |

## ⚖️ Compare files

| Key | Action |
|-----|--------|
| `F3` / `N` | Next difference |
| `Shift+F3` / `P` | Previous difference |

## 🖱️ Mouse

| Action | Effect |
|--------|--------|
| Scroll | Scroll content (panels, Viewer, Editor) |
| Click / drag a scroll bar | A page that way / follow the pointer (Viewer, Editor) |
| Click / drag the minimap | The rows there in the middle of the view / follow the pointer (Viewer, Editor, Compare) |
| Double-click | Open directories and archives, or open files as Enter does |
| Click a column heading | Sort by it, again to reverse |
| Click the path | Edit it in place, as Ctrl+L |
| Click a drive icon | Send the panel to that drive |
| Click the git branch | List the repository's branches, to switch to another |
| Click **Remote** by the clock | Show the remote's code, as `Alt+W` does |
| Click an F-key | Press it |
| Click a tree's mark | Open or close that directory (double-click a name: `Enter`) |
