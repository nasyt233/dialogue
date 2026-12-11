//! Terminal session management.
//!
//! The UI may need to draw to `/dev/tty` (Unix) or `CONOUT$` (Windows) even
//! when stdout is captured by a shell command substitution. Crossterm's input
//! and raw-mode helpers already use the console when stdin is redirected, so
//! the only special handling needed is choosing the right output writer.

use std::io::{self, IsTerminal, Write};

use crossterm::{
    cursor::{Hide, Show},
    event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture},
    execute,
    style::ResetColor,
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};

pub struct Session {
    out: Box<dyn Write>,
    active: bool,
}

impl Session {
    pub fn start(mut out: Box<dyn Write>) -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let setup = execute!(
            out,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste,
            Hide,
            Clear(ClearType::All),
            ResetColor
        );
        if let Err(e) = setup {
            let _ = terminal::disable_raw_mode();
            return Err(e);
        }
        Ok(Self { out, active: true })
    }

    pub fn restore(&mut self) {
        if !self.active {
            return;
        }
        let _ = execute!(
            self.out,
            Show,
            DisableBracketedPaste,
            DisableMouseCapture,
            LeaveAlternateScreen,
            ResetColor
        );
        let _ = self.out.flush();
        let _ = terminal::disable_raw_mode();
        self.active = false;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.restore();
    }
}

/// One writer for the renderer and one for session setup/restore.
pub fn open_writers() -> io::Result<(Box<dyn Write>, Box<dyn Write>)> {
    #[cfg(windows)]
    let _ = crossterm::ansi_support::supports_ansi();

    if io::stdout().is_terminal() {
        Ok((Box::new(io::stdout()), Box::new(io::stdout())))
    } else {
        #[cfg(unix)]
        {
            use std::fs::File;
            let a = File::options().read(true).write(true).open("/dev/tty")?;
            let b = a.try_clone()?;
            Ok((Box::new(a), Box::new(b)))
        }
        #[cfg(windows)]
        {
            use std::fs::OpenOptions;
            let a = OpenOptions::new().write(true).open("CONOUT$")?;
            let b = a.try_clone()?;
            Ok((Box::new(a), Box::new(b)))
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "redirected dialogs are only supported on Unix and Windows",
            ))
        }
    }
}

pub fn terminal_size() -> (u16, u16) {
    terminal::size().unwrap_or((80, 24))
}
