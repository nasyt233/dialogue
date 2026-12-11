//! Using dialogue as a Rust library.
//!
//! Run with: cargo run --example lib_demo

use std::io;

fn main() -> io::Result<()> {
    dialogue::msgbox_with_title("dialogue lib", "来自 Rust 库的问候。\n\n按 Enter 继续。")?;

    let name = dialogue::input("请输入名字", "小明")?.unwrap_or_else(|| "匿名".to_string());
    let keep_going = dialogue::yesno(format!("你好，{name}。继续体验吗？"))?.unwrap_or(false);
    if !keep_going {
        return Ok(());
    }

    let choice = dialogue::menu("选择一项", [("1", "选项一"), ("2", "选项二")])?;
    let picked = dialogue::file("选择一个文件", ".")?;
    let day = dialogue::date("选择日期")?;
    let clock = dialogue::time("选择时间")?;
    #[cfg(unix)]
    let command = "uname -a";
    #[cfg(windows)]
    let command = "ver";
    #[cfg(not(any(unix, windows)))]
    let command = "echo hello";
    let exit = dialogue::run_command("执行命令", command)?;

    dialogue::msgbox(format!(
        "菜单：{choice:?}\n文件：{picked:?}\n日期：{day:?}\n时间：{clock:?}\n命令退出码：{exit:?}"
    ))?;
    Ok(())
}
