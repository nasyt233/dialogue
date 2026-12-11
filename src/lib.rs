//! `dialogue` — a modern, mouse-friendly dialog library and CLI.
//!
//! # Quick start
//!
//! The high-level API takes over the terminal (raw mode + alternate screen) for
//! the duration of one dialog and restores it afterwards:
//!
//! ```no_run
//! fn main() -> std::io::Result<()> {
//!     dialogue::msgbox("你好，dialogue！")?;
//!     let name = dialogue::input("请输入名字", "小明")?.unwrap_or_default();
//!     if dialogue::yesno("继续吗？")?.unwrap_or(false) {
//!         dialogue::msgbox(format!("你好，{name}"))?;
//!     }
//!     Ok(())
//! }
//! ```
//!
//! For menus, file pickers and typed results:
//!
//! ```no_run
//! fn main() -> std::io::Result<()> {
//!     let choice = dialogue::menu("选择", [("1", "选项一"), ("2", "选项二")])?;
//!     let file = dialogue::file("选择文件", "~")?;
//!     let day = dialogue::date("选择日期")?;
//!     let clock = dialogue::time("选择时间")?;
//!     println!("{choice:?} {file:?} {day:?} {clock:?}");
//!     Ok(())
//! }
//! ```
//!
//! The API is synchronous and blocks until the user confirms or cancels. Results
//! are returned as [`Option`] where `None` means the user cancelled.
//!
//! Advanced callers can use [`api::run_ui`] with their own terminal session and
//! [`app::Dialog`], or inspect [`cli::parse_args`] for the CLI dialect.

pub mod ansi;
pub mod api;
pub mod app;
pub mod canvas;
pub mod cli;
pub mod color;
pub mod date;
pub mod demo;
pub mod exec;
pub mod markup;
pub mod stream;
pub mod tty;

pub use api::{
    date, file, folder, input, menu, msgbox, msgbox_with_title, run_cli, run_command, run_ui, show,
    time, yesno,
};
pub use app::Outcome;
pub use cli::{Config, Kind, MenuItem};
pub use date::Date;
pub use stream::StreamMsg;
