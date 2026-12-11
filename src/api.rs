//! High-level, easy-to-use API for other Rust programs.
//!
//! Every function owns the terminal for the duration of one dialog, then
//! restores it. Results are `Option`s: `None` means the user cancelled.

use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use crate::ansi::{self, AnsiScreen};
use crate::app::{Dialog, Outcome};
use crate::canvas::Renderer;
use crate::cli::{Config, Kind, MenuItem, Size};
use crate::color::Color;
use crate::date::Date;
use crate::exec;
use crate::stream::{self, StreamMsg};
use crate::tty;

/// Run one dialog on the current terminal without reading stdin.
///
/// `preview` is optional pre-parsed ANSI output, and `stream` is an optional
/// live progress stream. Most callers should use [`show`] or the convenience
/// functions instead.
pub fn run_ui(
    config: Config,
    preview: Option<AnsiScreen>,
    stream: Option<Receiver<StreamMsg>>,
) -> io::Result<Outcome> {
    let (session_out, ui_out) = tty::open_writers()?;
    let mut session = tty::Session::start(session_out)?;
    let (width, height) = tty::terminal_size();
    let mut renderer = Renderer::new(std::io::BufWriter::new(ui_out));
    let mut dialog = Dialog::new(config, preview, stream, width, height);
    let result = dialog.run(&mut renderer);
    session.restore();
    result
}

/// Show a dialog from a programmatic [`Config`].
///
/// Progress dialogs consume stdin as a stream; `Kind::Run` resolves its command
/// from `config.run_command`, stdin, or the message (in that order). Other
/// dialogs do not read stdin.
pub fn show(mut config: Config) -> io::Result<Outcome> {
    match config.kind {
        Kind::Progress => {
            if io::stdin().is_terminal() {
                return Err(invalid("进度对话框需要管道输入（stdin）"));
            }
            let rx = stream::spawn_stdin_stream();
            run_ui(config, None, Some(rx))
        }
        Kind::Run => {
            let command = resolve_run_command(&mut config)?;
            let child = exec::spawn(&command)?;
            run_ui(config, None, Some(child.rx))
        }
        _ => run_ui(config, None, None),
    }
}

/// Run a CLI-style dialog, including static stdin previews.
///
/// This is what the `dialogue` binary uses. It reads all piped stdin for static
/// boxes, streams it for progress boxes, and starts a child command for `run`.
pub fn run_cli(mut config: Config) -> io::Result<Outcome> {
    let stdin_is_tty = io::stdin().is_terminal();
    match config.kind {
        Kind::Progress => {
            if stdin_is_tty {
                return Err(invalid(
                    "进度框需要管道输入，例如：\n  tar -xzf 包.tar.gz 2>&1 | dialogue zip \"正在解压\"",
                ));
            }
            let rx = stream::spawn_stdin_stream();
            run_ui(config, None, Some(rx))
        }
        Kind::Run => {
            let command = resolve_run_command(&mut config)?;
            let child = exec::spawn(&command)?;
            run_ui(config, None, Some(child.rx))
        }
        _ => {
            let preview = if stdin_is_tty {
                None
            } else {
                let mut buf = Vec::new();
                io::stdin().read_to_end(&mut buf)?;
                if buf.is_empty() {
                    None
                } else {
                    Some(ansi::parse(&buf))
                }
            };
            run_ui(config, preview, None)
        }
    }
}

/// Resolve a `run` command from its positional argument, stdin, or message.
pub fn resolve_run_command(config: &mut Config) -> io::Result<String> {
    if let Some(command) = config.run_command.as_ref() {
        let command = command.trim().to_string();
        if !command.is_empty() {
            config.run_command = Some(command.clone());
            return Ok(command);
        }
    }
    if !io::stdin().is_terminal() {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        let command = buf.trim().to_string();
        if !command.is_empty() {
            config.run_command = Some(command.clone());
            return Ok(command);
        }
    }
    if config.message_given {
        let command = config.message.trim().to_string();
        if !command.is_empty() {
            config.run_command = Some(command.clone());
            config.message = Kind::Run.default_message().to_string();
            config.message_given = false;
            return Ok(command);
        }
    }
    Err(invalid(
        "run 对话框缺少命令：dialogue run \"提示\" \"命令\" 或 echo 命令 | dialogue run",
    ))
}

impl Config {
    /// Create a simple config with the given box kind and prompt text.
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        let given = message.into();
        let message_given = !given.trim().is_empty();
        let message = if message_given {
            given
        } else {
            kind.default_message().to_string()
        };
        Self {
            kind,
            box_keyword: None,
            title: None,
            message,
            message_given,
            size: Size::default(),
            backtitle: None,
            clear: false,
            bg: Color::Default,
            run_command: None,
            items: Vec::new(),
            default_item: None,
            initial: String::new(),
            start_path: PathBuf::new(),
            ok_label: None,
            cancel_label: None,
            no_cancel: false,
            default_no: false,
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_backtitle(mut self, backtitle: impl Into<String>) -> Self {
        self.backtitle = Some(backtitle.into());
        self
    }

    pub fn with_size(mut self, height: u16, width: u16) -> Self {
        self.size = Size {
            height,
            width,
            list_height: None,
        };
        self
    }

    pub fn with_list_height(mut self, height: u16) -> Self {
        self.size.list_height = Some(height);
        self
    }

    pub fn with_background(mut self, color: Color) -> Self {
        self.bg = color;
        self
    }

    pub fn with_clear(mut self) -> Self {
        self.clear = true;
        self
    }

    pub fn with_items(mut self, items: Vec<MenuItem>) -> Self {
        self.items = items;
        self
    }

    pub fn with_initial(mut self, value: impl Into<String>) -> Self {
        self.initial = value.into();
        self
    }

    pub fn with_start_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.start_path = path.into();
        self
    }

    pub fn with_run_command(mut self, command: impl Into<String>) -> Self {
        self.run_command = Some(command.into());
        self
    }
}

// ---------------------------------------------------------------------------
// Convenience functions
// ---------------------------------------------------------------------------

/// Show a message box.
pub fn msgbox(text: impl Into<String>) -> io::Result<()> {
    let config = Config::new(Kind::MsgBox, text);
    show(config)?;
    Ok(())
}

/// Show a message box with a title bar.
pub fn msgbox_with_title(title: impl Into<String>, text: impl Into<String>) -> io::Result<()> {
    let config = Config::new(Kind::MsgBox, text).with_title(title);
    show(config)?;
    Ok(())
}

/// Ask a yes/no question. `None` means cancelled, `Some(false)` is No.
pub fn yesno(prompt: impl Into<String>) -> io::Result<Option<bool>> {
    match show(Config::new(Kind::YesNo, prompt))? {
        Outcome::Value(value) if value == "true" => Ok(Some(true)),
        Outcome::No => Ok(Some(false)),
        _ => Ok(None),
    }
}

/// Prompt for a single line of text. `None` means cancelled.
pub fn input(prompt: impl Into<String>, default: impl Into<String>) -> io::Result<Option<String>> {
    let config = Config::new(Kind::Input, prompt).with_initial(default);
    match show(config)? {
        Outcome::Value(value) => Ok(Some(value)),
        _ => Ok(None),
    }
}

/// Show a menu and return the selected tag. `None` means cancelled.
pub fn menu<I, T, U>(prompt: impl Into<String>, items: I) -> io::Result<Option<String>>
where
    I: IntoIterator<Item = (T, U)>,
    T: Into<String>,
    U: Into<String>,
{
    let items = items
        .into_iter()
        .map(|(tag, label)| MenuItem {
            tag: tag.into(),
            label: label.into(),
        })
        .collect();
    let config = Config::new(Kind::Menu, prompt).with_items(items);
    match show(config)? {
        Outcome::Value(tag) => Ok(Some(tag)),
        _ => Ok(None),
    }
}

/// Pick an existing file. `None` means cancelled.
pub fn file(prompt: impl Into<String>, start: impl Into<PathBuf>) -> io::Result<Option<PathBuf>> {
    let config = Config::new(Kind::File, prompt).with_start_path(start);
    match show(config)? {
        Outcome::Value(value) => Ok(Some(PathBuf::from(value))),
        _ => Ok(None),
    }
}

/// Pick a folder. `None` means cancelled.
pub fn folder(prompt: impl Into<String>, start: impl Into<PathBuf>) -> io::Result<Option<PathBuf>> {
    let config = Config::new(Kind::Folder, prompt).with_start_path(start);
    match show(config)? {
        Outcome::Value(value) => Ok(Some(PathBuf::from(value))),
        _ => Ok(None),
    }
}

/// Pick a date. `None` means cancelled.
pub fn date(prompt: impl Into<String>) -> io::Result<Option<Date>> {
    match show(Config::new(Kind::Date, prompt))? {
        Outcome::Value(value) => Ok(Date::from_iso(&value)),
        _ => Ok(None),
    }
}

/// Pick a time. Returns `(hour, minute, second)`. `None` means cancelled.
pub fn time(prompt: impl Into<String>) -> io::Result<Option<(u32, u32, u32)>> {
    match show(Config::new(Kind::Time, prompt))? {
        Outcome::Value(value) => {
            let mut parts = value.split(':');
            let hour = parts.next().and_then(|p| p.parse().ok());
            let minute = parts.next().and_then(|p| p.parse().ok());
            let second = parts.next().and_then(|p| p.parse().ok());
            Ok(match (hour, minute, second) {
                (Some(h), Some(m), Some(s)) => Some((h, m, s)),
                _ => None,
            })
        }
        _ => Ok(None),
    }
}

/// Execute a shell command inside the streaming console.
///
/// Returns the child's exit status when the command finished before the dialog
/// was closed, or `None` if the user closed the console early.
pub fn run_command(
    prompt: impl Into<String>,
    command: impl Into<String>,
) -> io::Result<Option<i32>> {
    let command = command.into();
    let config = Config::new(Kind::Run, prompt).with_run_command(command.clone());
    let child = exec::spawn(&command)?;
    let status = std::sync::Arc::clone(&child.status);
    let _ = run_ui(config, None, Some(child.rx))?;
    let code = status.lock().ok().and_then(|guard| *guard);
    Ok(code)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
