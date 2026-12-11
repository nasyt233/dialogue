use std::io::{self, IsTerminal, Write};
use std::panic::{self, AssertUnwindSafe};

use dialogue::app::Outcome;
use dialogue::canvas::Renderer;
use dialogue::cli::{self, Command};
use dialogue::{api, demo, tty};

fn main() {
    std::process::exit(real_main());
}

fn real_main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse_args(args) {
        Ok(Command::Help) => {
            print!("{}", cli::help_text());
            0
        }
        Ok(Command::Version) => {
            println!("dialogue {}", cli::VERSION);
            0
        }
        Ok(Command::Demo) => run_demo_mode(),
        Ok(Command::Run(config, warnings)) => {
            for warning in warnings {
                eprintln!("dialogue: {warning}");
            }
            run_dialog(config)
        }
        Err(err) => {
            eprintln!("dialogue: {err}");
            3
        }
    }
}

fn run_demo_mode() -> i32 {
    if !io::stdout().is_terminal() {
        print!("{}", cli::help_text());
        return 0;
    }
    let (session_out, ui_out) = match tty::open_writers() {
        Ok(v) => v,
        Err(_) => {
            print!("{}", cli::help_text());
            return 0;
        }
    };
    let mut session = match tty::Session::start(session_out) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("dialogue: 无法初始化终端（{e}）");
            return 3;
        }
    };
    let mut renderer = Renderer::new(std::io::BufWriter::new(ui_out));
    let old_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(|| -> io::Result<()> {
        loop {
            match demo::showcase(&mut renderer)? {
                demo::DemoChoice::Quit => break Ok(()),
                demo::DemoChoice::Launch(id) => demo::launch(id, &mut renderer)?,
            }
        }
    }));
    session.restore();
    drop(renderer);
    panic::set_hook(old_hook);
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(e)) => {
            eprintln!("dialogue: 演示界读出错：{e}");
            3
        }
        Err(payload) => panic_exit(payload),
    }
}

fn run_dialog(config: cli::Config) -> i32 {
    let old_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(|| api::run_cli(config)));
    panic::set_hook(old_hook);

    match result {
        Ok(Ok(outcome)) => print_outcome(outcome),
        Ok(Err(e)) => {
            eprintln!("dialogue: {e}");
            3
        }
        Err(payload) => panic_exit(payload),
    }
}

/// `dialog` writes its result to stderr, and the common POSIX idiom
/// `result=$(dialog ... 2>&1 1>/dev/tty)` therefore captures stderr while the UI
/// stays on the terminal. We mirror that when stdout is a TTY and stderr is
/// redirected; otherwise results go to stdout for easy `$(...)` capture.
fn print_outcome(outcome: Outcome) -> i32 {
    let to_stderr = io::stdout().is_terminal() && !io::stderr().is_terminal();
    let mut out: Box<dyn Write> = if to_stderr {
        Box::new(io::stderr())
    } else {
        Box::new(io::stdout())
    };
    let code = match outcome {
        Outcome::Value(value) => {
            let _ = writeln!(out, "{value}");
            0
        }
        Outcome::Done => 0,
        Outcome::No => {
            let _ = writeln!(out, "false");
            1
        }
        Outcome::Cancel => 2,
    };
    let _ = out.flush();
    code
}

fn panic_exit(payload: Box<dyn std::any::Any + Send>) -> i32 {
    let msg = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "未知错误".to_string());
    eprintln!("dialogue: 内部错误：{msg}");
    3
}
