# 🛠️ FM84 - Install, Build & Run

How to get fm84 onto a machine and start it. The [README](../README.md) has the short version, [USAGE.md](USAGE.md) everything fm84 does, and `man ./doc/fm84.1` the manual page.

## 📦 From crates.io

```bash
cargo install --locked fm84
```

*`--locked` builds with the exact dependency versions fm84 was tested against. The binary lands in `~/.cargo/bin`, and the same command again updates it.*

## 📀 Pre-built binaries

Pre-built binaries beam down from the neon sky, on [GitHub Releases](https://github.com/coltwillcox/fm84/releases):

| Platform | Architecture | Format |
|----------|--------------|--------|
| **Linux** | x86_64, ARM64 | `.tar.gz` |
| **macOS** | Intel, Apple Silicon | `.tar.gz` |
| **Windows** | x86_64 | `.zip` |

```bash
# Extract and run
tar -xzf fm84-v*.tar.gz
./fm84
```

*No cargo? No problem. Grab a binary and jack in.*

## 🦀 From source

```bash
# Clone the future
git clone https://github.com/coltwillcox/fm84.git
cd fm84

# Compile with cargo
cargo build --release

# Launch into the neon grid
cargo run --release
```

### Dependencies

- **Rust** 1.93 or newer (2024 edition)
- **ratatui** - TUI framework
- **crossterm** - Terminal magic
- **syntect** - Syntax highlighting
- **image** - Decoding pictures for the Viewer
- **age** - Encryption for the floppy lock
- **chrono** - Time vibes

## ⌨️ Command line

```bash
fm84                    # panels and tabs where you left them (or the current directory)
fm84 ~/Music            # left panel in ~/Music
fm84 ~/Music /mnt       # left in ~/Music, right in /mnt
fm84 --shell-init bash  # print cd84 for bash (or zsh, fish, powershell)
fm84 --choosedir FILE   # on quitting, write the active panel's directory to FILE
fm84 --help             # usage, and where the config lives
fm84 --version          # fm84 0.59.0
```

`man ./doc/fm84.1` reads the manual page from a checkout; the release archives carry `fm84.1` beside the binary, for `/usr/local/share/man/man1`.

## 📍 cd84 - leave the shell where fm84 was left

`cd84` runs fm84 and, on quitting, leaves the shell in the active panel's directory. Add one line to your shell's startup file, then start fm84 as `cd84`:

```bash
eval "$(fm84 --shell-init bash)"                               # ~/.bashrc
eval "$(fm84 --shell-init zsh)"                                # ~/.zshrc
fm84 --shell-init fish | source                                # ~/.config/fish/config.fish
fm84 --shell-init powershell | Out-String | Invoke-Expression  # $PROFILE
```

**Shift+F10** quits without moving the shell. More in [USAGE.md](USAGE.md#-cd84---leave-the-shell-where-fm84-was-left).
