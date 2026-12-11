//! Command line parsing with a deliberately forgiving whiptail/dialog dialect.
//!
//! Both `--menu`, `-menu` and the bare `menu` sub-command form are accepted,
//! options may appear in any order, and the classic trailing `height width`
//! arguments are understood as well.

use std::path::PathBuf;

use crate::color::{parse_color, Color};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    MsgBox,
    YesNo,
    Input,
    Menu,
    File,
    Folder,
    Date,
    Time,
    /// Live streaming progress console for piped tar/unzip/curl/wget/git output.
    Progress,
    /// Execute a command and stream its combined stdout/stderr into the console.
    Run,
}

impl Kind {
    pub fn from_keyword(s: &str) -> Option<Self> {
        let s = s
            .trim_start_matches('-')
            .to_ascii_lowercase()
            .replace('_', "-");
        match s.as_str() {
            "msgbox" | "message" | "msg" | "infobox" => Some(Self::MsgBox),
            "yesno" | "yes-no" => Some(Self::YesNo),
            "input" | "inputbox" | "input-box" => Some(Self::Input),
            "menu" => Some(Self::Menu),
            "file" | "filebox" | "fselect" | "files" => Some(Self::File),
            "fold" | "folder" | "directory" | "dselect" | "dir" => Some(Self::Folder),
            "date" | "calendar" => Some(Self::Date),
            "time" | "timebox" => Some(Self::Time),
            "zip" | "unzip" | "tar" | "7z" | "rar" | "compress" | "extract" | "pack"
            | "archive" | "dow" | "download" | "curl" | "wget" | "aria2" | "aria2c" | "git"
            | "gitclone" | "git-clone" | "clone" | "progress" | "stream" => Some(Self::Progress),
            "run" | "exec" | "cmd" | "shell" => Some(Self::Run),
            _ => None,
        }
    }

    pub fn default_title(self) -> &'static str {
        match self {
            Self::MsgBox => "消息",
            Self::YesNo => "确认",
            Self::Input => "输入",
            Self::Menu => "菜单",
            Self::File => "选择文件",
            Self::Folder => "选择文件夹",
            Self::Date => "选择日期",
            Self::Time => "选择时间",
            Self::Progress => "进度",
            Self::Run => "执行",
        }
    }

    pub fn default_message(self) -> &'static str {
        match self {
            Self::MsgBox => "消息",
            Self::YesNo => "确定吗？",
            Self::Input => "请输入内容",
            Self::Menu => "请选择一项",
            Self::File => "请选择或搜索文件",
            Self::Folder => "请选择一个文件夹",
            Self::Date => "请选择一个日期",
            Self::Time => "请选择一个时间",
            Self::Progress => "正在处理",
            Self::Run => "执行命令",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub height: u16,
    pub width: u16,
    /// Menu / list height (the third number in the classic syntax).
    pub list_height: Option<u16>,
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub tag: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub kind: Kind,
    pub box_keyword: Option<String>,
    pub title: Option<String>,
    pub message: String,
    pub message_given: bool,
    pub size: Size,
    pub backtitle: Option<String>,
    pub clear: bool,
    pub run_command: Option<String>,
    pub bg: Color,
    pub items: Vec<MenuItem>,
    pub default_item: Option<String>,
    pub initial: String,
    pub start_path: PathBuf,
    pub ok_label: Option<String>,
    pub cancel_label: Option<String>,
    pub no_cancel: bool,
    pub default_no: bool,
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Command {
    Run(Config, Vec<String>),
    /// Interactive gallery showing every dialog with a live preview.
    Demo,
    /// Plain text help (used by --help and when no TTY is available).
    Help,
    Version,
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Command, String> {
    let mut positional: Vec<String> = Vec::new();
    let mut kind: Option<Kind> = None;
    let mut box_keyword: Option<String> = None;
    let mut title: Option<String> = None;
    let mut backtitle: Option<String> = None;
    let mut bg = Color::Default;
    let mut size_opt: Option<Size> = None;
    let mut clear = false;
    let mut default_item: Option<String> = None;
    let mut initial_opt: Option<String> = None;
    let mut ok_label: Option<String> = None;
    let mut cancel_label: Option<String> = None;
    let mut no_cancel = false;
    let mut default_no = false;
    let mut warnings: Vec<String> = Vec::new();
    let raw_args: Vec<String> = args.into_iter().collect();
    let mut iter = raw_args.clone().into_iter().peekable();
    let mut end_of_options = false;

    while let Some(arg) = iter.next() {
        if !end_of_options && arg == "--" {
            end_of_options = true;
            continue;
        }
        let is_option = !end_of_options && arg.len() > 1 && arg.starts_with('-');
        if !is_option {
            positional.push(arg);
            continue;
        }
        let trimmed = arg.trim_start_matches('-');
        let (name, inline) = match trimmed.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (trimmed, None),
        };
        let key = name.to_ascii_lowercase().replace('_', "-");
        let take_value = |iter: &mut std::iter::Peekable<std::vec::IntoIter<String>>,
                          inline: Option<String>|
         -> Option<String> { inline.or_else(|| iter.next()) };
        match key.as_str() {
            "help" | "h" | "?" => return Ok(Command::Help),
            "version" | "v" => return Ok(Command::Version),
            "clear" => clear = true,
            "title" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --title 缺少内容".to_string())?;
                title = Some(v);
            }
            "backtitle" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --backtitle 缺少内容".to_string())?;
                backtitle = Some(v);
            }
            "bg-color" | "background" | "background-color" | "bg" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --bg-color 缺少颜色".to_string())?;
                bg = parse_color(&v).ok_or_else(|| {
                    format!("无法识别的背景颜色：{v}（可用 red、#ff8800、196 等）")
                })?;
            }
            "size" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --size 缺少尺寸，例如 \"30 20\"".to_string())?;
                size_opt = Some(parse_size_string(&v)?);
            }
            "default-item" | "default" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --default-item 缺少默认项".to_string())?;
                default_item = Some(v);
            }
            "default-text" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --default-text 缺少默认文本".to_string())?;
                initial_opt = Some(v);
            }
            "ok-button" | "ok-label" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --ok-button 缺少文本".to_string())?;
                ok_label = Some(v);
            }
            "cancel-button" | "cancel-label" => {
                let v = take_value(&mut iter, inline)
                    .ok_or_else(|| "选项 --cancel-button 缺少文本".to_string())?;
                cancel_label = Some(v);
            }
            "no-cancel" | "nocancel" => no_cancel = true,
            "default-no" | "defaultno" => default_no = true,
            // Common options accepted for script compatibility but not needed
            // by this implementation.
            "output-fd" | "input-fd" | "aspect" | "column-separator" | "timeout"
            | "help-button" | "help-label" | "extra-button" | "extra-label" | "password"
            | "menu-height" | "form-height" | "begin" | "exit-label" | "item-help" => {
                let _ = take_value(&mut iter, inline);
            }
            "stdout" | "stderr" | "separate-output" | "single-quoted" | "no-collapse"
            | "scrolltext" | "no-shadow" | "no-mouse" | "mouse" | "colors" | "no-lines"
            | "tab-correct" | "cr-wrap" | "no-items" | "beep" | "beep-after" | "insecure"
            | "print-maxsize" | "print-version" | "no-tags" | "help-status" | "ignore" => {}
            k => {
                if let Some(box_kind) = Kind::from_keyword(k) {
                    if kind.is_some() && kind != Some(box_kind) {
                        return Err(format!("同时指定了多个对话框类型：{:?}", k));
                    }
                    if box_kind == Kind::Progress {
                        box_keyword = Some(k.to_string());
                    }
                    kind = Some(box_kind);
                    if let Some(text) = inline {
                        positional.push(text);
                    }
                } else {
                    warnings.push(format!("忽略未知选项：{arg}"));
                }
            }
        }
    }

    if raw_args.is_empty() {
        // Running `dialogue` on a terminal opens the showcase; when stdout is
        // captured, main falls back to rendering the plain text help.
        return Ok(Command::Demo);
    }
    if raw_args.len() == 1 {
        match raw_args[0].to_ascii_lowercase().as_str() {
            "help" | "demo" => return Ok(Command::Demo),
            "-h" | "--help" => return Ok(Command::Help),
            "version" | "-v" | "--version" => return Ok(Command::Version),
            _ => {}
        }
    }

    let mut pos = positional;
    if kind.is_none() {
        if let Some(first) = pos.first() {
            if let Some(k) = Kind::from_keyword(first) {
                if k == Kind::Progress {
                    box_keyword = Some(first.trim_start_matches('-').to_ascii_lowercase());
                }
                kind = Some(k);
                pos.remove(0);
            } else {
                kind = Some(Kind::MsgBox);
            }
        } else {
            return Err("缺少对话框类型或消息内容\\n运行 dialogue --help 查看用法".to_string());
        }
    }
    let kind = kind.unwrap();

    let mut message = if pos.is_empty() {
        String::new()
    } else {
        pos.remove(0)
    };
    message = crate::markup::decode_arg(&message);
    let message_given = !message.is_empty();
    if message.is_empty() {
        message = if kind == Kind::Progress {
            progress_copy(box_keyword.as_deref()).1.to_string()
        } else {
            kind.default_message().to_string()
        };
    }

    let mut positional_size: Option<Size> = None;
    let mut run_command: Option<String> = None;
    if kind != Kind::Run && pos.len() >= 2 && is_u16(&pos[0]) && is_u16(&pos[1]) {
        let height = pos[0].parse().unwrap_or(0);
        let width = pos[1].parse().unwrap_or(0);
        pos.drain(0..2);
        positional_size = Some(Size {
            height,
            width,
            list_height: None,
        });
    }

    let mut items = Vec::new();
    match kind {
        Kind::MsgBox | Kind::YesNo => {
            if !pos.is_empty() {
                // Be forgiving about unquoted extra words instead of panicking.
                let extra = pos
                    .drain(..)
                    .map(|s| crate::markup::decode_arg(&s))
                    .collect::<Vec<_>>()
                    .join(" ");
                message.push(' ');
                message.push_str(&extra);
            }
        }
        Kind::Input => {
            if !pos.is_empty() {
                let rest = pos
                    .drain(..)
                    .map(|s| crate::markup::decode_arg(&s))
                    .collect::<Vec<_>>()
                    .join(" ");
                if !rest.is_empty() {
                    initial_opt = Some(rest);
                }
            }
        }
        Kind::Menu => {
            // The optional third positional number is the list height. Consume
            // it only when the remaining tokens can still be understood as
            // either classic pairs or the compact "1:item 2:item" form.
            if positional_size.is_some() && !pos.is_empty() && is_u16(&pos[0]) {
                let mut candidate = pos.clone();
                let list_height = candidate.remove(0).parse::<u16>().unwrap_or(0);
                let pairs_ok = !candidate.is_empty() && candidate.len() % 2 == 0;
                let compact_ok = parse_compact_menu(&candidate).is_some();
                if pairs_ok || compact_ok {
                    pos = candidate;
                    if let Some(size) = positional_size.as_mut() {
                        size.list_height = Some(list_height);
                    }
                }
            }
            if let Some(compact) = parse_compact_menu(&pos) {
                items = compact;
            } else {
                if pos.len() % 2 != 0 {
                    return Err(format!(
                        "菜单参数必须成对出现（标签 描述），或使用 \"1:描述 2:描述\" 简写；当前剩下 {} 个参数",
                        pos.len()
                    ));
                }
                let mut it = pos.drain(..);
                while let (Some(tag), Some(label)) = (it.next(), it.next()) {
                    items.push(MenuItem {
                        tag: crate::markup::decode_arg(&tag),
                        label: crate::markup::decode_arg(&label),
                    });
                }
            }
        }
        Kind::File | Kind::Folder => {
            if !pos.is_empty() {
                let rest = pos
                    .drain(..)
                    .map(|s| crate::markup::decode_arg(&s))
                    .collect::<Vec<_>>()
                    .join(" ");
                if !rest.is_empty() {
                    initial_opt = Some(rest);
                }
            }
        }
        Kind::Date | Kind::Time => {
            if !pos.is_empty() {
                return Err(format!(
                    "{} 对话框不接受额外参数：{:?}",
                    kind.default_title(),
                    pos
                ));
            }
        }
        Kind::Progress => {
            if !pos.is_empty() {
                let extra = pos
                    .drain(..)
                    .map(|s| crate::markup::decode_arg(&s))
                    .collect::<Vec<_>>()
                    .join(" ");
                message.push(' ');
                message.push_str(&extra);
            }
        }
        Kind::Run => {
            if !pos.is_empty() {
                // Keep the command verbatim; do not decode markup escapes.
                run_command = Some(std::mem::take(&mut pos).join(" "));
            }
        }
    }

    let mut size = positional_size.or(size_opt).unwrap_or_default();
    if size.list_height.is_none() {
        size.list_height = size_opt.and_then(|s| s.list_height);
    }
    if kind == Kind::Menu {
        if let Some(item) = &default_item {
            if !items.iter().any(|i| i.tag == *item) {
                warnings.push(format!("默认菜单项 {item:?} 不在菜单中"));
            }
        }
    }

    let initial = initial_opt.unwrap_or_default();
    let start_path = if matches!(kind, Kind::File | Kind::Folder) {
        if initial.is_empty() {
            match kind {
                Kind::File => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
                _ => home_dir(),
            }
        } else {
            expand_tilde(&initial)
        }
    } else {
        PathBuf::new()
    };

    // Folders use the same `initial` slot for their start path; keep the field
    // empty for non-path dialogs.
    let initial = if matches!(kind, Kind::File | Kind::Folder) {
        String::new()
    } else {
        initial
    };

    Ok(Command::Run(
        Config {
            kind,
            box_keyword,
            title: title.map(|t| crate::markup::decode_arg(&t)),
            message,
            message_given,
            size,
            backtitle: backtitle.map(|t| crate::markup::decode_arg(&t)),
            clear,
            bg,
            run_command,
            items,
            default_item: default_item.map(|s| crate::markup::decode_arg(&s)),
            initial,
            start_path,
            ok_label: ok_label.map(|s| crate::markup::decode_arg(&s)),
            cancel_label: cancel_label.map(|s| crate::markup::decode_arg(&s)),
            no_cancel,
            default_no,
        },
        warnings,
    ))
}

/// Parse the compact menu form `"1:这是1 2:这是2"` (quoted or split into
/// several shell words). Returns None when any token does not have a tag.
fn parse_compact_menu(tokens: &[String]) -> Option<Vec<MenuItem>> {
    if tokens.is_empty() {
        return None;
    }
    let joined = tokens.join(" ");
    let mut items = Vec::new();
    for part in joined.split_whitespace() {
        let (tag, label) = part.split_once(':')?;
        if tag.is_empty() {
            return None;
        }
        items.push(MenuItem {
            tag: crate::markup::decode_arg(tag),
            label: crate::markup::decode_arg(label),
        });
    }
    if items.is_empty() {
        None
    } else {
        Some(items)
    }
}

fn is_u16(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) && s.parse::<u16>().is_ok()
}

fn parse_size_string(s: &str) -> Result<Size, String> {
    let nums: Vec<u16> = s
        .split([',', 'x', 'X', ' '])
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            p.trim()
                .parse::<u16>()
                .map_err(|_| format!("尺寸格式错误：{s:?}（应为 \"高 宽\" 或 \"高 宽 列表高\"）"))
        })
        .collect::<Result<_, _>>()?;
    if nums.is_empty() || nums.len() > 3 {
        return Err(format!(
            "尺寸格式错误：{s:?}（应为 \"高 宽\" 或 \"高 宽 列表高\"）"
        ));
    }
    Ok(Size {
        height: nums[0],
        width: *nums.get(1).unwrap_or(&0),
        list_height: nums.get(2).copied(),
    })
}

pub(crate) fn home_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(profile);
        }
        if let (Some(drive), Some(path)) =
            (std::env::var_os("HOMEDRIVE"), std::env::var_os("HOMEPATH"))
        {
            let mut home = PathBuf::from(drive);
            home.push(path);
            return home;
        }
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn expand_tilde(s: &str) -> PathBuf {
    if s == "~" {
        home_dir()
    } else if let Some(rest) = s.strip_prefix("~/") {
        home_dir().join(rest)
    } else {
        PathBuf::from(s)
    }
}

/// Default (title, message) for the streaming progress aliases.
pub fn progress_copy(keyword: Option<&str>) -> (&'static str, &'static str) {
    let key = keyword.unwrap_or("").to_ascii_lowercase();
    if key.contains("git") || key.contains("clone") {
        ("Git", "正在克隆仓库")
    } else if key.contains("zip")
        || key.contains("tar")
        || key.contains("unzip")
        || key.contains("rar")
        || key.contains("7z")
        || key.contains("compress")
        || key.contains("extract")
        || key.contains("pack")
        || key.contains("archive")
    {
        ("压缩", "正在处理压缩包")
    } else if key.contains("dow")
        || key.contains("curl")
        || key.contains("wget")
        || key.contains("aria")
    {
        ("下载", "正在下载")
    } else {
        ("进度", "正在处理")
    }
}

pub fn help_text() -> String {
    format!(
        r#"dialogue {VERSION} — 给 shell 脚本用的现代对话框（鼠标 / 滚轮 / 真彩色）

用法:
  dialogue [类型] [选项] [文本] [高度 宽度] [参数...]
  dialogue --类型 "文本" [高度 宽度] [参数...]

类型:
  msgbox   消息框                        yesno   是/否确认（输出 true/false）
  input    单行输入                      menu    菜单（标签 + 描述成对出现）
  file     文件选择（可搜索）              fold    文件夹选择（可搜索）
  date     日期选择（日历）                time    时间选择
  zip/dow/git  流式进度框：显示实时日志、进度条和原始 ANSI 颜色
  run      执行命令：实时显示 stdout/stderr 与退出码

常用选项:
  --title "文本"          标题，支持 <color=red> 等标记
  --backtitle "文本"      屏幕顶部横幅（dialog 兼容）
  --size "高 宽 [列表高]"  0 0 表示按内容自动调整；也可直接写两个位置数字
  --bg-color "颜色"       背景颜色，如 red / #ff8800 / 196 / teal
  --clear                 纯色清屏背景（默认是轻微渐变）
  --default-item TAG      菜单默认选中项
  --ok-button / --cancel-button  自定义按钮文案
  --defaultno             yesno 默认选中“否”
  --help / --version      文字帮助 / 版本
  dialogue / dialogue help  打开交互式演示（所有对话框的预览和示例）

兼容写法:
  选项前缀用 --、- 或省略都可以；同时兼容 dialog / whiptail 的
  "文本 高度 宽度 [列表高] ..." 参数顺序，以及 --inputbox、--fselect、
  --dselect、--calendar、--timebox 等别名。

文本标记:
  <color=red>红色</color>   <color=#ff8800>橙色</color>
  <b>粗体</b>  <i>斜体</i>  <u>下划线</u>  <dim>暗色</dim>
  \n 换行，\\n 显示字面量 \n；管道输入会保留原来的 ANSI 颜色。

示例:
  dialogue --title "title" --msgbox "你好" 30 20
  dialogue -clear -yesno "确定与否"
  dialogue --bg-color "red" -menu "菜单" --size "0 0 0"
  dialogue menu "<color=red>名字</color>选择菜单" 小明 "选项小明"
  dialogue menu "菜单2" 0 0 0 "1:这是1 2:这是2"    # 菜单简写
  dialogue --input "请输入名字" 0 0 "小明"
  dialogue --file "请选择或搜索文件" 0 0 "/root"
  dialogue fold 请选择一个\n文件夹
  dialogue date 请选择一个<color=#ffffff>日期</color>
  dialogue run "执行命令" "uname -a"
  echo "uname -a" | dialogue run
  neofetch | dialogue msgbox 系统状态
  tar -xzvf xxx.tar.gz 2>&1 | dialogue zip "正在解压"
  curl -o "1.tar.gz" "URL" 2>&1 | dialogue dow "正在下载"
  git clone https://github.com/nasyt233/dialogue 2>&1 | dialogue git "正在克隆仓库"

输出与退出码:
  普通值输出到 stdout。msgbox 无输出。
  yesno 输出 true 或 false。取消时不输出，退出码 2。
  兼容 dialog 的捕获写法：result=$(dialogue ... 2>&1 1>/dev/tty)
  确认 0，否 1，取消 2，参数错误 3。
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Config {
        match parse_args(args.iter().map(|s| s.to_string())).unwrap() {
            Command::Run(c, _) => c,
            _ => panic!("expected run"),
        }
    }

    #[test]
    fn parses_msgbox_with_size() {
        let c = parse(&["--title", "title", "--msgbox", "你好", "30", "20"]);
        assert_eq!(c.kind, Kind::MsgBox);
        assert_eq!(c.title.as_deref(), Some("title"));
        assert_eq!(c.message, "你好");
        assert_eq!(c.size.height, 30);
        assert_eq!(c.size.width, 20);
    }

    #[test]
    fn parses_menu_pairs() {
        let c = parse(&["menu", "菜单", "1", "这是1", "2", "这是2"]);
        assert_eq!(c.kind, Kind::Menu);
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[0].tag, "1");
        assert_eq!(c.items[1].label, "这是2");
    }

    #[test]
    fn parses_menu_whiptail_syntax() {
        let c = parse(&["--menu", "选择", "0", "0", "5", "a", "选项A", "b", "选项B"]);
        assert_eq!(c.size.height, 0);
        assert_eq!(c.size.width, 0);
        assert_eq!(c.size.list_height, Some(5));
        assert_eq!(c.items.len(), 2);
    }

    #[test]
    fn parses_menu_numeric_tags_without_size() {
        let c = parse(&["menu", "选择", "1", "这是1", "2", "这是2"]);
        assert_eq!(c.size.height, 0);
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[0].tag, "1");
    }

    #[test]
    fn parses_compact_menu() {
        let c = parse(&["menu", "菜单2", "0", "0", "0", "1:这是1 2:这是2"]);
        assert_eq!(c.kind, Kind::Menu);
        assert_eq!(c.size.list_height, Some(0));
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[0].tag, "1");
        assert_eq!(c.items[0].label, "这是1");
        assert_eq!(c.items[1].tag, "2");
        assert_eq!(c.items[1].label, "这是2");
    }

    #[test]
    fn parses_compact_menu_split_by_shell() {
        let c = parse(&["menu", "菜单2", "0", "0", "0", "1:这是1", "2:这是2"]);
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[1].label, "这是2");
    }

    #[test]
    fn parses_run_command() {
        let c = parse(&["run", "执行命令", "uname -a"]);
        assert_eq!(c.kind, Kind::Run);
        assert_eq!(c.message, "执行命令");
        assert_eq!(c.run_command.as_deref(), Some("uname -a"));
    }

    #[test]
    fn parses_run_without_command() {
        let c = parse(&["run"]);
        assert_eq!(c.kind, Kind::Run);
        assert!(c.run_command.is_none());
    }

    #[test]
    fn parses_backtitle() {
        let c = parse(&["--backtitle", "顶部横幅", "--msgbox", "hi"]);
        assert_eq!(c.backtitle.as_deref(), Some("顶部横幅"));
    }

    #[test]
    fn parses_input_default() {
        let c = parse(&["--input", "请输入名字", "0", "0", "小明"]);
        assert_eq!(c.kind, Kind::Input);
        assert_eq!(c.initial, "小明");
        assert_eq!(c.size.height, 0);
    }

    #[test]
    fn parses_file_path() {
        let c = parse(&["--file", "请选择", "0", "0", "/root"]);
        assert_eq!(c.kind, Kind::File);
        assert_eq!(c.start_path, PathBuf::from("/root"));
    }

    #[test]
    fn size_option_and_clear() {
        let c = parse(&["--bg-color", "red", "-menu", "菜单", "--size", "0 0 0"]);
        assert_eq!(c.kind, Kind::Menu);
        assert_eq!(c.bg, parse_color("red").unwrap());
        assert_eq!(c.size.list_height, Some(0));
    }

    #[test]
    fn decodes_newline_escapes() {
        let c = parse(&["fold", "请选择一个\\n文件夹"]);
        assert_eq!(c.message, "请选择一个\n文件夹");
    }

    #[test]
    fn help_and_version() {
        assert!(matches!(
            parse_args(["help".into()]).unwrap(),
            Command::Demo
        ));
        assert!(matches!(
            parse_args(["--help".into()]).unwrap(),
            Command::Help
        ));
        assert!(matches!(
            parse_args(["--help".into()]).unwrap(),
            Command::Help
        ));
        assert!(matches!(
            parse_args(["--version".into()]).unwrap(),
            Command::Version
        ));
    }
}
