mod ansi;
mod app;
mod canvas;
mod cli;
mod color;
mod date;
mod demo;
mod markup;
mod stream;
mod tty;

use std::io::{self, IsTerminal, Read, Write};
use std::panic::{self, AssertUnwindSafe};

use app::{Dialog, Outcome};
use canvas::Renderer;
use cli::{Command, Kind};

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
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "未知错误".to_string());
            eprintln!("dialogue: 内部错误：{msg}");
            3
        }
    }
}

fn run_dialog(config: cli::Config) -> i32 {
    let stdin_is_tty = io::stdin().is_terminal();
    let progress = config.kind == Kind::Progress;

    if progress && stdin_is_tty {
        eprintln!("dialogue: 进度框需要管道输入，例如：");
        eprintln!("  tar -xzvf 包.tar.gz | dialogue zip \"正在解压\"");
        eprintln!("  curl -o 文件 URL | dialogue dow \"正在下载\"");
        eprintln!("  git clone 仓库地址 | dialogue git \"正在克隆仓库\"");
        return 3;
    }

    let stream = if progress {
        Some(stream::spawn_stdin_stream())
    } else {
        None
    };

    // Static boxes consume the whole pipe first; the progress boxes stream it.
    let preview = if !progress && !stdin_is_tty {
        let mut buf = Vec::new();
        match io::stdin().read_to_end(&mut buf) {
            Ok(_) if !buf.is_empty() => Some(ansi::parse(&buf)),
            _ => None,
        }
    } else {
        None
    };

    let (session_out, ui_out) = match tty::open_writers() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("dialogue: 需要交互终端才能显示界面（{e}）");
            return 3;
        }
    };
    let (width, height) = tty::terminal_size();
    let mut session = match tty::Session::start(session_out) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("dialogue: 无法初始化终端（{e}）");
            return 3;
        }
    };
    let mut renderer = Renderer::new(std::io::BufWriter::new(ui_out));
    let mut dialog = Dialog::new(config, preview, stream, width, height);

    let old_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(|| dialog.run(&mut renderer)));
    session.restore();
    drop(renderer);
    panic::set_hook(old_hook);
    let _ = io::stdout().flush();

    match result {
        Ok(Ok(outcome)) => match outcome {
            Outcome::Value(value) => {
                println!("{value}");
                0
            }
            Outcome::Done => 0,
            Outcome::No => {
                println!("false");
                1
            }
            Outcome::Cancel => 2,
        },
        Ok(Err(e)) => {
            eprintln!("dialogue: 界面读写出错：{e}");
            3
        }
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "未知错误".to_string());
            eprintln!("dialogue: 内部错误：{msg}");
            3
        }
    }
}
