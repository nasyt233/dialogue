//! Execute a shell command and stream its merged output into the console.

use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::stream::StreamMsg;

pub struct CommandStream {
    pub rx: Receiver<StreamMsg>,
    /// Shared child exit status, available after the reader thread finishes.
    pub status: Arc<Mutex<Option<i32>>>,
}

/// Run `command` with the platform shell, merging stderr into stdout so the
/// console keeps the original ordering. stdin is closed so the command never
/// steals the dialog's keyboard input.
pub fn spawn(command: &str) -> io::Result<CommandStream> {
    let mut cmd = platform_shell(command);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("无法捕获命令输出"))?;
    let (tx, rx) = mpsc::channel();
    let status = Arc::new(Mutex::new(None));
    let shared = Arc::clone(&status);
    thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(StreamMsg::Data(buf[..n].to_vec())).is_err() {
                        let _ = child.kill();
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        if let Ok(mut slot) = shared.lock() {
            *slot = Some(code);
        }
        let _ = tx.send(StreamMsg::Exit(code));
        let _ = tx.send(StreamMsg::Eof);
    });
    Ok(CommandStream { rx, status })
}

#[cfg(unix)]
fn platform_shell(command: &str) -> Command {
    let shell = if std::path::Path::new("/bin/sh").exists() {
        "/bin/sh"
    } else {
        "sh"
    };
    let mut cmd = Command::new(shell);
    cmd.arg("-c").arg(format!("exec 2>&1\n{command}"));
    cmd
}

#[cfg(windows)]
fn platform_shell(command: &str) -> Command {
    let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
    let mut cmd = Command::new(shell);
    cmd.args(["/D", "/S", "/C"]).arg(format!("{command} 2>&1"));
    cmd
}

#[cfg(not(any(unix, windows)))]
fn platform_shell(command: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(format!("exec 2>&1\n{command}"));
    cmd
}
