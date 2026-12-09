# 🌆 FM84 - File Manager '84

<div align="center">
<pre>
███████╗███╗   ███╗ █████╗ ██╗  ██╗
██╔════╝████╗ ████║██╔══██╗██║  ██║
█████╗  ██╔████╔██║╚█████╔╝███████║
██╔══╝  ██║╚██╔╝██║██╔══██╗╚════██║
██║     ██║ ╚═╝ ██║╚█████╔╝     ██║
╚═╝     ╚═╝     ╚═╝ ╚════╝      ╚═╝
</pre>
</div>

<div align="center">

💜 *A synthwave-infused dual-pane TUI file manager, forged in Rust* 💜

**Version 0.60.0** ▀▄▀▄ *Neon Dreams Edition*

</div>

---

> ⚠️ **WARNING: ALPHA SOFTWARE** ⚠️
>
> *This is a work in progress!*
>
> Things **will** break. Features **may** eat your files. Use at your own risk.
> Back up your data. Trust no one. Not even this README.
>
> *We're still soldering the circuits on this one, choom.*

<table align="center">
<tr>
<td colspan="2" align="center" valign="top"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-0.png" width="776"><br><sub><b>Dual panes</b><br>198 ROM folders beside a package tree. Each pane carries its own drive strip, the Name/Ext/Size/Modified/Attributes columns, and the free space on its own filesystem.</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-1.png" width="380"><br><sub><b>Alt+F10 - Directory tree</b><br>The same ROM folders as the tree of the drive, ncd-style, opened down to where the panel was. Enter sends the other panel there.</sub></td>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-2.png" width="380"><br><sub><b>F11 - Options</b><br>Panels, behaviour, appearance, viewer and editor. Every row changes in place with <code>Enter</code> or <code>&larr;</code>/<code>&rarr;</code>.</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-3.png" width="380"><br><sub><b>Outrun</b><br>One of eighteen palettes - hot pink on near-black.</sub></td>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-4.png" width="380"><br><sub><b>Nord</b><br>The muted blue-grey end of the same range.</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-5.png" width="380"><br><sub><b>Picard</b><br>A starship's console - orange, periwinkle and tan on black, the cursor a deep blue band.</sub></td>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-6.png" width="380"><br><sub><b>Military</b><br>Olive drab and khaki, with brass titles and an amber marker.</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-7.png" width="380"><br><sub><b>Catppuccin Latte</b><br>Light themes too, and the whole interface follows the palette, viewer and editor included.</sub></td>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-8.png" width="380"><br><sub><b>F12 - Preview</b><br>The opposite pane shows whatever the cursor is on, without leaving the panel you are in.</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-9.png" width="380"><br><sub><b>F3 - Images</b><br>A JPEG as coloured ASCII, each character on its own colour. <code>F</code> switches Fit and Fill, <code>+</code>/<code>-</code> zoom, <code>X</code> cycles Image, Text and Hex.</sub></td>
<td align="center" valign="top" width="50%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-main-10.png" width="380"><br><sub><b>F4 - Editor</b><br>Syntax highlighting, line numbers, selection and undo - editing fm84's own source.</sub></td>
</tr>
</table>

<table align="center">
<tr>
<td colspan="4" align="center"><sub><b>On the phone</b> - scan the code fm84 shows, and its page opens in the phone's browser, in fm84's theme and language. Nothing to install.</sub></td>
</tr>
<tr>
<td align="center" valign="top" width="25%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-phone-0.png" width="180"><br><sub><b>Alt+W - Remote</b><br>The active panel's listing to tap, the cursor on amiga, and a pad of keys - for a terminal on a TV across the room.</sub></td>
<td align="center" valign="top" width="25%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-phone-1.png" width="180"><br><sub><b>Alt+Shift+Q - Receive</b><br>Three pictures sent from the phone into the panel, each with its bar, each whole or not at all.</sub></td>
<td align="center" valign="top" width="25%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-phone-2.png" width="180"><br><sub><b>Alt+V - Clipboard</b><br>Typed on the phone, to go onto fm84's clipboard or into a note in the panel's directory.</sub></td>
<td align="center" valign="top" width="25%"><img src="https://raw.githubusercontent.com/coltwillcox/fm84/master/images/screen-phone-3.png" width="180"><br><sub><b>Alt+V - The other way</b><br>Three names copied in fm84 with Alt+C, brought to the phone with a tap.</sub></td>
</tr>
</table>

---

## 🔮 The Vibe

Step into the neon-lit streets of '84. Where files flow like synth waves and directories pulse with purple energy. FM84 is your retro-futuristic companion for navigating the filesystem - dual-pane style, just like the legends intended.

Built with 💜 in **Rust** using **Ratatui** + **Crossterm**.

---
## ⚡ Features

*The highlights; [FEATURES.md](https://github.com/coltwillcox/fm84/blob/master/doc/FEATURES.md) lists everything, one line each, and [USAGE.md](https://github.com/coltwillcox/fm84/blob/master/doc/USAGE.md) has it all in full.*

### 🗂️ Navigation
- **Dual panes** with **tabs** in each, swapped with Ctrl+U, synced with Alt+I
- **Go anywhere** - Ctrl+L with Tab completion, back and forward, history, bookmarks, Alt+J jump as zoxide ranks, Ctrl+P command palette
- **Drive strip** - every drive named and told apart: SSD, spinning disk, USB, network, cloud, encrypted, nearly full
- **Git** - the branch after the path, marks on each name, staging from the panel, any commit opened as a folder

### 🔍 Search and filter
- **Type-ahead search**, **Ctrl+S filter** and **Ctrl+B flat view** of a whole tree
- **Alt+F7 find files** by name, content, regex, size and age
- **Duplicates**, **dossier**, **ghost hunt** and **impostor hunt**, fed to the panel

### 📝 File operations
- **Copy, move, rename, delete** with progress, cancel, room checked first, and **Ctrl+Z undo**
- **Multi-rename** by patterns and by what is inside the files, sorting into folders as it goes
- **The directory as text** in the editor, **mixtapes**, **the trash as a folder**, **split and join**
- **Floppy lock** with age, **checksums**, **compare** and **two-way sync**
- **Space map** - directory sizes as bars behind the rows, or a treemap screen

### 📦 Archives
- zip, 7z and tar in gzip, zstd, xz or bzip2, **gone into like directories** and written into, with AES-256 passwords

### 🎨 Viewer, Editor and Preview
- **F3** views text, hex, images as coloured ASCII and sound as waveforms, follows logs and steps through git history
- **F4** edits with syntax highlighting, safe saves and a hex mode
- **F12** shows the file under the cursor in the other panel

### 📡 Phone and network
- **Share, receive and swap the clipboard with a phone** by QR code, nothing to install
- **Remote** - the phone drives fm84 on a TV across the room
- **Null modem** - files to another fm84 on the network

### ⚙️ Options
- **18 themes** and **23 languages** built in, everything changed in place in F11
- **For fun** - an Outrun progress bar, exploding rows, a BIOS-style POST screen, a night drive and arcade high scores

---

## 🎹 Keybindings

The everyday ones - [KEYS.md](https://github.com/coltwillcox/fm84/blob/master/doc/KEYS.md) has every key, and F1 lists them inside fm84.

| Key | Action |
|-----|--------|
| `Tab` | Switch panels |
| `Enter` / `Backspace` | Open / go to parent |
| `Space` / `Insert` | Select |
| `F2` / `F3` / `F4` | Rename / view / edit |
| `F5` / `F6` / `F7` | Copy / move / new directory |
| `F8` / `Shift+F8` | Trash / delete permanently |
| `Ctrl+Z` | Undo the last file operation |
| `Ctrl+E` | Edit the names as text |
| `F9` / `F10` | Terminal / quit |
| `F11` / `F12` | Options / preview |
| `Ctrl+L` | Go to a path |
| `Ctrl+P` | Command palette: every action, by name |
| `Ctrl+S` / `Alt+F7` | Filter / find files |
| `Ctrl+T` / `Ctrl+W` | New / close tab |

---

## 🛠️ Install

```bash
cargo install --locked fm84
```

Or grab a pre-built binary for Linux, macOS or Windows from [GitHub Releases](https://github.com/coltwillcox/fm84/releases), or build from source. [INSTALL.md](https://github.com/coltwillcox/fm84/blob/master/doc/INSTALL.md) has all three, the command line, and `cd84`, which leaves the shell where fm84 was left.

---

## 📚 Documentation

- [FEATURES.md](https://github.com/coltwillcox/fm84/blob/master/doc/FEATURES.md) - everything fm84 does, one line each
- [USAGE.md](https://github.com/coltwillcox/fm84/blob/master/doc/USAGE.md) - everything fm84 does, in full
- [KEYS.md](https://github.com/coltwillcox/fm84/blob/master/doc/KEYS.md) - every key; F1 lists them inside fm84 too
- [INSTALL.md](https://github.com/coltwillcox/fm84/blob/master/doc/INSTALL.md) - installing, building, the command line and `cd84`
- [ABOUT.md](https://github.com/coltwillcox/fm84/blob/master/doc/ABOUT.md) - the palette, and what inspired it
- [CHANGELOG.md](https://github.com/coltwillcox/fm84/blob/master/CHANGELOG.md) - what changed in each version
- `man ./doc/fm84.1` from a checkout, `man ./fm84.1` from a release archive - the manual page

---

## 📜 License

*Ride free through the neon grid.*

Released under the [MIT License](https://github.com/coltwillcox/fm84/blob/master/LICENSE) - use it, change it, ship it, keep the notice.

---

<p align="center">
  <strong>💜 FM84 💜</strong><br>
  <em>Where every file operation feels like a synth drop</em><br>
  <code>▀▄▀▄▀▄ v0.60.0 ▄▀▄▀▄▀</code>
</p>
