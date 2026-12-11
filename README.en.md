# dialogue

**English** | [简体中文](README.md)

> A modern, mouse-friendly `dialog` / `whiptail` replacement written in Rust — with true-color ANSI pipe rendering, wheel support, live progress consoles, and a small Rust library API.

[![CI](https://github.com/nasyt233/dialogue/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/nasyt233/dialogue/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nasyt233/dialogue)](https://github.com/nasyt233/dialogue/releases)
[![Crates.io](https://img.shields.io/crates/v/dialogue-tui.svg)](https://crates.io/crates/dialogue-tui)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

![dialogue interactive demo gallery](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/help-gallery.png)

`dialogue` is designed for shell scripts: it keeps the familiar `dialog` / `whiptail` style but gives the UI a modern makeover, plus capabilities the originals do not have: preserving the original ANSI colors of piped command output, and showing live logs and progress bars for `tar`, `curl`, `wget`, `aria2c` and `git clone`. It runs on Linux, macOS and Windows 10+ terminals.

## Screenshots

| Backtitle + message box | Menu with backtitle |
| --- | --- |
| ![message box](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/msgbox.png) | ![menu](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/menu.png) |
| **Run a command** | **Live download progress** |
| ![run command](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/run.png) | ![download progress](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/progress.png) |

## Features

- **Modern TUI** — rounded panels, soft gradient backdrops, true-color theme, hover and selection states.
- **Mouse + wheel** — click buttons and rows, wheel-scroll exactly one line/item at a time, `Shift` + wheel for horizontal scrolling.
- **Clear button focus** — the focused button is highlighted in amber and marked with `▶ label ◀`, so switching between “Select” and “Cancel” with `Tab` is obvious.
- **ANSI pipe rendering** — parses the output of `neofetch`, `ls --color`, `git`, etc. into a screen grid while preserving true-color/256-color SGR, cursor movement and wide characters.
- **Live progress consoles** — `dialogue zip` / `dow` / `git` stream stdin and refresh the progress bar, latest status line, byte count and elapsed time in real time.
- **Run commands** — `dialogue run "prompt" "command"` executes a shell command with stdout/stderr merged, showing a live console and the exit status.
- **Cross-platform** — Linux (including Termux/proot), macOS, and Windows 10+; one-click installers included.
- **Flexible layout** — `0 0` auto-sizes; `--size "height width [list-height]"` fixes it; classic `dialog`/`whiptail` positional sizes are accepted.
- **Rich markup** — `<color=red>`, `<color=#ff8800>`, `<b>`, `<u>`, `<bg=blue>` and nested tags.
- **Interactive help** — run `dialogue` or `dialogue help` to open a gallery with 16 demos, previews and runnable examples.
- **TTY aware** — works with `name=$(dialogue --input ...)`: the UI goes to `/dev/tty` while stdout stays clean. The classic `dialog` idiom `2>&1 1>/dev/tty` is supported too.
- **Rust library** — `msgbox()`, `yesno()`, `input()`, `menu()`, file/folder/date/time pickers and `run_command()`.
- **Small static-friendly binary** — size-optimized release profile; about 670 KiB for the stripped aarch64 build.

## Install

### One-line install (recommended)

GitHub is the default source; GitCode is a fallback mirror. The script detects Linux / macOS / Windows (Git Bash) and amd64 / arm64:

```bash
curl -fsSL https://raw.githubusercontent.com/nasyt233/dialogue/main/install.sh | sh
```

Native Windows PowerShell:

```powershell
iwr -useb https://raw.githubusercontent.com/nasyt233/dialogue/main/install.ps1 | iex
```

You can also download [install.sh](install.sh), inspect it, and run it locally. Installation priority: `$PREFIX/bin` (Termux) → `/usr/local/bin` → `~/.local/bin`; Windows installs to `%LOCALAPPDATA%\Programs\dialogue`.

### Prebuilt packages

GitHub Releases include:

- Raw binaries used by the installer: `dialogue-0.1.0-linux-amd64`, `linux-arm64`, `win-amd64.exe`, `macos-amd64`
- `dialogue-0.1.0-linux-amd64.tar.gz` / `linux-arm64` / `win-amd64` / `macos-amd64`
- `dialogue_0.1.0-1_amd64.deb`, `dialogue_0.1.0-1_arm64.deb`
- `.rpm` packages for x86_64 / aarch64
- `.apk` packages for Alpine x86_64 / aarch64
- `SHA256SUMS`

> macOS artifacts are built by a separate workflow and attached to the release a few minutes after Linux/Windows. Apple Silicon falls back to the x86_64 (Rosetta) build when the arm64 runner is busy.

```bash
# Debian / Ubuntu
sudo dpkg -i dialogue_0.1.0-1_amd64.deb

# Fedora / RHEL / openSUSE
sudo rpm -i dialogue-0.1.0-1.x86_64.rpm

# Alpine
sudo apk add --allow-untrusted dialogue_0.1.0-r1_x86_64.apk

# Or unpack the portable tarball
tar -xzf dialogue-0.1.0-linux-amd64.tar.gz
install -m755 dialogue ~/.local/bin/
```

> The system packages install `/usr/bin/dialogue` and documentation under `/usr/share/doc/dialogue/`.

### Cargo

The GitHub project is named `dialogue`. On crates.io the package is **`dialogue-tui`**, because the name `dialogue` is already taken by an unrelated crate. The library name and binary name are still `dialogue`:

```bash
cargo install dialogue-tui
dialogue --version
```

### From source

Requires Rust 1.74+ and a true-color terminal.

```bash
git clone https://github.com/nasyt233/dialogue.git
cd dialogue
cargo build --release
install -m755 target/release/dialogue ~/.local/bin/dialogue
```

To use the old command name in scripts:

```bash
alias dialog=dialogue
```

## Quick start

```bash
dialogue                                         # open the interactive demo gallery
dialogue help                                    # same
dialogue run "Execute command" "uname -a"
dialogue --title "title" --msgbox "Hello" 30 20
dialogue -clear -yesno "Are you sure?"
dialogue --bg-color "red" -menu "Menu" --size "0 0 0" 1 "Option one" 2 "Option two"
dialogue menu "<color=red>Name</color> pick" alice "Alice" bob "Bob"
dialogue menu "Menu 2" 0 0 0 "1:This is 1 2:This is 2"
dialogue --backtitle "Installer" --title "Confirm" --yesno "Continue?" 10 60
dialogue --input "Your name" 0 0 "Alice"
dialogue --file "Choose a file" 0 0 "/root"
dialogue fold "Choose a folder\nand continue"
dialogue date "Choose a <color=#ffffff>date</color>"
dialogue time "Choose a time\:"
```

Shell integration:

```bash
name=$(dialogue --input "Your name")
file=$(dialogue file "Choose a file")
if [ "$(dialogue yesno "Correct?")" = "true" ]; then
    echo "Processing $name / $file"
fi
tag=$(dialogue menu "Pick one" 1 "One" 2 "Two")

# classic dialog capture idiom
name=$(dialogue --input "Name" 0 0 Alice 2>&1 1>/dev/tty)
```

> Box types can be written as `menu`, `--menu` or `-menu`; options can appear in any order.

## Dialog types

| Type | Syntax | Notes |
| --- | --- | --- |
| Message | `msgbox "text" [height width]` | Rich text / piped content; Enter or Esc closes |
| Yes/No | `yesno "question"` | Prints `true` or `false`; No exits 1, Esc cancels with exit 2 |
| Input | `input "prompt" [height width] ["default"]` | Cursor editing, Home/End, Ctrl+U/K/W, paste |
| Menu | `menu "prompt" tag "label" [tag "label"...]` | Supports `--default-item` |
| Compact menu | `menu "prompt" 0 0 0 "1:label 2:label"` | Tag/label separated by `:` |
| File | `file "prompt" [height width] [start path]` | Browse, type to filter, Ctrl+H for hidden files |
| Folder | `fold "prompt" [height width] [start path]` | Tab to the “Choose this folder” button |
| Date | `date "prompt"` | Arrow keys change day, PgUp/PgDn change month, Home = today |
| Time | `time "prompt"` | ←/→ select hour/minute/second, ↑/↓ or wheel adjusts |
| Progress | `zip` / `dow` / `git "prompt"` | Streams stdin; live log and progress bar |
| Run | `run "prompt" "command"` | Runs `/bin/sh -c`; shows stdout/stderr and exit code |
| Run from stdin | `echo "command" \| dialogue run` | Reads the command from stdin |

`date` prints `YYYY-MM-DD`; `time` prints `HH:MM:SS`.

## Options

| Option | Description |
| --- | --- |
| `--title "text"` | Title bar text; supports markup |
| `--backtitle "text"` | Banner at the top of the screen (`dialog` compatible) |
| `--size "height width [list-height]"` | Fixed size; `0 0` (or omitted) auto-sizes; third number is the list height |
| `--bg-color "color"` | Backdrop color: name, `#rrggbb`, `#rgb`, or ANSI 0–255 |
| `--clear` | Use a solid backdrop instead of the subtle gradient |
| `--default-item TAG` | Default selected menu item |
| `--ok-button` / `--cancel-button` | Custom button labels |
| `--defaultno` | Make No the default focus in `yesno` |
| `--no-cancel` | Hide the Cancel button (input/file/etc.) |
| `--help` / `--version` | Plain-text help / version |
| `dialogue` / `dialogue help` / `dialogue demo` | Open the interactive gallery |

## Markup

```bash
dialogue msgbox 'Normal <color=red>red</color> <color=#ff8800>orange</color> <b>bold</b>'
```

| Tag | Effect |
| --- | --- |
| `<color=red>…</color>` | Foreground: name, hex, ANSI number, `rgb(r,g,b)` |
| `<color=#rrggbb>…</color>` | True color |
| `<bg=blue>…</bg>` | Background color |
| `<b>` / `<bold>` | Bold |
| `<i>` / `<italic>` | Italic |
| `<u>` / `<underline>` | Underline |
| `<dim>` | Dim |
| `<reverse>` | Reverse video |
| `<s>` | Strikethrough |

Color names include `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, `black`, `gray`, `orange`, `pink`, `violet`, `teal`, `aqua`, `gold`, `skyblue`, plus `bright-red` and similar variants. Closing tags restore the previous style.

Escapes:

- `\n` newline
- `\\n` literal `\n`
- `\t` four spaces
- `\:` literal `:`

## Pipes and ANSI colors

```bash
neofetch | dialogue msgbox "System status"
uname -a | dialogue yesno "System information"
ls --color=always -la | dialogue msgbox "Directory"
```

`dialogue` parses piped output into a terminal screen grid, preserving SGR true-color/256-color, cursor movement and erase sequences. Scroll with ↑/↓, PgUp/PgDn or the wheel; when the content is wider than the panel, use ←/→ or `Shift` + wheel.

## Streaming progress consoles

```bash
tar -xzvf archive.tar.gz 2>&1 | dialogue zip "Extracting"
unzip archive.zip 2>&1         | dialogue zip "Extracting"
curl -o 1.tar.gz URL 2>&1      | dialogue dow "Downloading"
wget URL 2>&1                  | dialogue dow "Downloading"
git clone repo-url 2>&1        | dialogue git "Cloning repository"
```

Aliases:

- Archive: `zip`, `unzip`, `tar`, `7z`, `rar`, `compress`, `extract`, `pack`, `archive`
- Download: `dow`, `download`, `curl`, `wget`, `aria2`, `aria2c`
- Git: `git`, `clone`, `gitclone`, `git-clone`

> **Important:** `git clone`, `curl`, `wget` and `tar -v` write progress to stderr. Add `2>&1` so the console receives it; otherwise the UI shows a hint explaining this.

The progress console automatically:

1. Shows the prompt and progress bar at the top;
2. Detects `42%`, `Receiving objects: 45%`, `100%[====>]`, curl meter rows, aria2 percentages, etc.;
3. Shows the latest status line, bytes read, elapsed time, and for `run`, the exit status;
4. Renders the log below in its original ANSI colors;
5. Stays open when the input ends — press Enter / Esc / the Close button to return.

When no percentage is available (for example `tar -xzvf`), a moving indeterminate bar is shown. Scroll the log with the wheel or ↑/↓; it resumes following when you return to the bottom.

> A pipe cannot see the upstream command's exit code. Use `${PIPESTATUS[0]}` if needed, or use `dialogue run "prompt" "command"` instead.

## Run a command

```bash
dialogue run "Execute command" "uname -a"
echo "uname -a" | dialogue run
```

`run` executes the command with `/bin/sh -c`, merges stderr into stdout while preserving order, and shows the output, elapsed time and exit status live. The command's stdin is closed so it cannot steal keyboard input. The dialog itself prints nothing to stdout, making it a visual runner; the Rust API can return the exit code.

## dialog / whiptail compatibility

Common forms are supported:

```bash
dialogue --title "Prompt" --msgbox "Content" 10 60
dialogue --yesno "Continue?" 10 60
dialogue --inputbox "Name" 10 60 "Default"
dialogue --menu "Select" 20 60 10 1 "One" 2 "Two"
dialogue --calendar "Date" 0 0
dialogue --timebox "Time" 0 0
dialogue --clear --title "Title" --msgbox "Content" 0 0
dialogue --backtitle "Installer" --title "Confirm" --yesno "Continue?" 10 60
```

Project-specific short names (`--input`, `--file`, `--fold`, `--date`, `--time`) and no-dash box names are also accepted. `--backtitle` is rendered; `--stdout`, `--separate-output`, `--no-shadow` and similar options are accepted and ignored; unknown options produce a warning.

Differences from whiptail/dialog:

- **Results go to stdout** (easy `$(...)` capture), not stderr; `yesno` prints `true` / `false`.
- Cancel (Esc) prints nothing and exits 2; No prints `false` and exits 1.
- The UI uses the alternate screen and restores the terminal on exit.
- The UI tries `/dev/tty`, so command substitution and pipelines do not corrupt the screen.
- Supports the classic capture idiom `result=$(dialogue ... 2>&1 1>/dev/tty)`.

Exit codes: success `0`, No `1`, cancel `2`, argument or terminal error `3`.

## Keyboard and mouse

| Context | Controls |
| --- | --- |
| General | `Esc` cancel (close for message), `Tab` cycle body/buttons, `Enter` confirm |
| Message / pipe | `↑`/`↓`, PgUp/PgDn, Home/End to scroll; `←`/`→` horizontal |
| Yes/No | `←`/`→` or Tab to switch; `y` / `n` shortcuts |
| Input | Arrows, Home/End, Backspace/Delete, Ctrl+A/E/U/K/W, paste |
| Menu / files | `↑`/`↓`, PgUp/PgDn, Home/End |
| File search | Type to filter; Backspace removes a character, or goes up when empty; Ctrl+H toggles hidden files |
| Date | Arrows move the day, PgUp/PgDn change month, Home = today |
| Time | ←/→ select field, ↑/↓ adjust, PgUp/PgDn adjust by 5 |
| Buttons | Focused button is amber with `▶ label ◀`; Tab cycles |
| Mouse | Click buttons/rows; clicking an already selected row confirms; wheel scrolls one line/item |

## Rust library

The crate package is `dialogue-tui`; the library crate is `dialogue`:

```toml
[dependencies]
dialogue-tui = "0.1"
```

```rust
use std::io;

fn main() -> io::Result<()> {
    dialogue::msgbox("Hello, dialogue!")?;

    let name = dialogue::input("Your name", "Alice")?.unwrap_or_default();
    if dialogue::yesno(format!("Hello, {name}. Continue?"))?.unwrap_or(false) {
        let choice = dialogue::menu("Choose", [("1", "One"), ("2", "Two")])?;
        let file = dialogue::file("Choose a file", ".")?;
        let day = dialogue::date("Choose a date")?;
        let at = dialogue::time("Choose a time")?;
        let code = dialogue::run_command("Run command", "uname -a")?;
        dialogue::msgbox(format!("{choice:?} {file:?} {day:?} {at:?} exit={code:?}"))?;
    }
    Ok(())
}
```

Complete example: [`examples/lib_demo.rs`](examples/lib_demo.rs). Run it with:

```bash
cargo run --example lib_demo
```

| Function | Returns |
| --- | --- |
| `msgbox(text)` / `msgbox_with_title(title, text)` | `io::Result<()>` |
| `yesno(prompt)` | `io::Result<Option<bool>>` (`None` = cancel) |
| `input(prompt, default)` | `io::Result<Option<String>>` |
| `menu(prompt, items)` | `io::Result<Option<String>>` (selected tag) |
| `file(prompt, start)` / `folder(prompt, start)` | `io::Result<Option<PathBuf>>` |
| `date(prompt)` | `io::Result<Option<Date>>` |
| `time(prompt)` | `io::Result<Option<(u32, u32, u32)>>` |
| `run_command(prompt, command)` | `io::Result<Option<i32>>` (exit code; `None` if closed early) |
| `show(config)` / `run_ui(config, preview, stream)` | Advanced entry points |

> These high-level APIs take over the terminal (raw mode, alternate screen, mouse capture), block until the dialog closes, and restore the terminal before returning. Do not call them in the middle of another TUI's draw loop; use `Config` + `app::Dialog` + `canvas::Renderer` for embedding.

## Build, package and test

```bash
cargo build --release
cargo test
python3 tests/e2e.py                     # requires pip install pyte

# .deb / .rpm / .apk (requires nfpm on PATH)
bash packaging/build-packages.sh target/release/dialogue arm64 0.1.0 dist
```

The release workflow builds static Linux binaries (`x86_64` / `aarch64` musl) and Windows x64, then attaches tarballs, raw binaries, `.deb`, `.rpm`, `.apk` packages and `SHA256SUMS` to the GitHub Release. macOS is built by a separate workflow and attached afterwards.

## Project layout

```text
src/lib.rs         library entry + exports + docs
src/api.rs         high-level library API
src/main.rs        CLI entry, demo mode, result output
src/cli.rs         dialog/whiptail-compatible parser
src/app.rs         dialog state, layout, drawing, input handling
src/demo.rs        interactive `dialogue help` gallery
src/canvas.rs      double-buffered cell renderer
src/markup.rs      <color> markup, wrapping, escapes
src/ansi.rs        ANSI terminal emulator for piped input
src/color.rs       color parsing and theme
src/date.rs        calendar arithmetic
src/stream.rs      stdin stream for progress dialogs
src/exec.rs        `run` command execution + merged output
src/tty.rs         alternate screen / raw mode / mouse capture (Unix / Windows)
install.sh         one-line installer (GitHub first)
install.ps1        Windows PowerShell installer
packaging/         nfpm deb/rpm/apk packaging
scripts/           screenshot generator
```

## License

MIT © NAS油条 (nasyt) <sfsyt233@outlook.com>
