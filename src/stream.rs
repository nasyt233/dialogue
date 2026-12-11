//! Streaming stdin reader for the progress dialogs.
//!
//! The command on the left side of the pipe keeps writing while the UI is
//! visible, so stdin is read on a background thread and delivered in chunks.

use std::io::Read;
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[derive(Debug)]
pub enum StreamMsg {
    Data(Vec<u8>),
    /// Exit status of a child process started by `dialogue run`.
    Exit(i32),
    Eof,
}

pub fn spawn_stdin_stream() -> Receiver<StreamMsg> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 16 * 1024];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(StreamMsg::Data(buf[..n].to_vec())).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let _ = tx.send(StreamMsg::Eof);
    });
    rx
}
