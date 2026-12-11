//! Non-interactive CLI tests. Interactive behaviour is exercised by
//! `tests/e2e.py` with a pseudo-terminal.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_dialogue"))
        .args(args)
        .output()
        .expect("failed to run dialogue")
}

#[test]
fn help_text_is_available_without_a_terminal() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("用法"));
    assert!(text.contains("dialogue help"));
    assert!(text.contains("zip/dow/git"));
    assert!(text.contains("输出与退出码"));
}

#[test]
fn version_is_printed() {
    let out = run(&["--version"]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        concat!("dialogue ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn help_without_tty_falls_back_to_text() {
    let out = run(&["help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("交互式演示") || text.contains("用法"));
}

#[test]
fn invalid_size_is_reported() {
    let out = run(&["--size", "nope", "--msgbox", "hi"]);
    assert_eq!(out.status.code(), Some(3));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("尺寸格式错误"));
}

#[test]
fn invalid_color_is_reported() {
    let out = run(&["--bg-color", "definitely-not-a-color", "--msgbox", "hi"]);
    assert_eq!(out.status.code(), Some(3));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("无法识别的背景颜色"));
}

#[test]
fn missing_arguments_shows_help() {
    let out = run(&[]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("用法"));
}

#[test]
fn menu_requires_pairs() {
    let out = run(&["menu", "pick", "one"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("成对"));
}
