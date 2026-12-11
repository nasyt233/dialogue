# dialogue

**简体中文** | [English](README.en.md)

[![CI](https://github.com/nasyt233/dialogue/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/nasyt233/dialogue/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nasyt233/dialogue)](https://github.com/nasyt233/dialogue/releases)
[![Crates.io](https://img.shields.io/crates/v/dialogue-tui.svg)](https://crates.io/crates/dialogue-tui)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

> 用 Rust 重写的 `dialog` / `whiptail`：现代终端 UI、鼠标点击、滚轮滚动、真彩色，以及为管道设计的实时进度框。

`dialogue` 面向 shell 脚本：把脚本里的“弹窗”换成更好看、更顺手，同时尽量保持原有用法的版本，并补上 `dialog` 没有的能力：显示 `neofetch` 的原始 ANSI 颜色、实时展示 `tar` / `curl` / `git clone` 的进度。支持 Linux、macOS 和 Windows 10+ 终端。

![dialogue 交互式演示画廊](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/help-gallery.png)

## 特性

- **现代 TUI**：圆角面板、柔和渐变背景、暗色主题、真彩色、选中态 / 悬停态。
- **鼠标友好**：点击按钮、点击/双击列表项、滚轮一次一行；文件、菜单、日历、时间都支持。
- **按钮焦点明显**：当前键盘焦点用琥珀色和 `▶ 按钮 ◀` 标记，Tab 可清晰切换“选择 / 取消”。
- **管道颜色还原**：解析 `neofetch`、`ls --color`、`git` 等输出的 ANSI 序列，在对话框中原样显示颜色、光标定位和宽字符。
- **流式进度框**：`dialogue zip` / `dow` / `git` 在命令运行期间实时刷新日志与进度条，识别 curl、wget、aria2c、git 的百分比（进度命令记得加 `2>&1`）。
- **灵活尺寸**：`0 0` 自动调整，`--size "高 宽 [列表高]"` 固定；也接受 `dialog` / `whiptail` 的位置尺寸写法。
- **颜色标记**：`<color=red>`、`<color=#ff8800>`、`<b>` 等，支持嵌套。
- **命令执行**：`dialogue run` 直接运行 shell 命令，实时显示 stdout / stderr / 退出码。
- **跨平台**：支持 Linux（含 Termux/proot）、macOS、Windows 10+；提供一键安装脚本。
- **交互式帮助**：`dialogue` / `dialogue help` 打开演示画廊，所有类型的预览 + 可运行示例。
- **TTY 感知**：`name=$(dialogue --input ...)` 时 stdout 被捕获，界面自动走 `/dev/tty`，不会污染输出；也兼容 `2>&1 1>/dev/tty`。
- **可作为 Rust 库使用**：在 Cargo.toml 里加路径依赖，直接调用 `dialogue::msgbox()` / `yesno()` / `menu()` 等。

## 界面截图

| 返回顶部横幅 + 消息框 | 菜单 + backtitle |
| --- | --- |
| ![消息框](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/msgbox.png) | ![菜单](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/menu.png) |
| **命令执行** | **实时下载进度** |
| ![命令执行](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/run.png) | ![下载进度](https://raw.githubusercontent.com/nasyt233/dialogue/main/docs/images/progress.png) |

> 截图由真实 TUI 通过 `scripts/screenshots.py` 生成。

## 安装

需要 Rust 1.74+ 和一款支持真彩色的终端。

### 一键安装（推荐）

默认从 GitHub 下载，GitCode 作为备用镜像；自动识别 Linux / macOS / Windows（Git Bash）和 amd64 / arm64：

```bash
curl -fsSL https://raw.githubusercontent.com/nasyt233/dialogue/main/install.sh | sh
```

Windows 原生 PowerShell：

```powershell
iwr -useb https://raw.githubusercontent.com/nasyt233/dialogue/main/install.ps1 | iex
```

也可以先下载 [install.sh](install.sh) 检查后执行。安装目录优先级：`$PREFIX/bin`（Termux）→ `/usr/local/bin` → `~/.local/bin`；Windows 安装到 `%LOCALAPPDATA%\Programs\dialogue`。

### 预编译包

GitHub Releases 提供：

- 原始二进制（供一键安装脚本使用）：`dialogue-0.1.0-linux-amd64`、`linux-arm64`、`win-amd64.exe`、`macos-amd64`、`macos-arm64`
- `dialogue-0.1.0-linux-amd64.tar.gz` / `linux-arm64` / `win-amd64` / `macos-amd64` / `macos-arm64`
- `dialogue_0.1.0-1_amd64.deb`、`dialogue_0.1.0-1_arm64.deb`
- x86_64 / aarch64 的 `.rpm`
- Alpine x86_64 / aarch64 的 `.apk`
- `SHA256SUMS`

> macOS 产物由独立工作流构建并附加到 Release，可能比 Linux/Windows 产物晚几分钟出现；macOS arm64 在队列繁忙时安装脚本会回退到 x86_64（Rosetta）版本。

```bash
# Debian / Ubuntu
sudo dpkg -i dialogue_0.1.0-1_amd64.deb

# Fedora / RHEL / openSUSE
sudo rpm -i dialogue-0.1.0-1.x86_64.rpm

# Alpine
sudo apk add --allow-untrusted dialogue_0.1.0-r1_x86_64.apk

# 或使用免安装压缩包
tar -xzf dialogue-0.1.0-linux-amd64.tar.gz
install -m755 dialogue ~/.local/bin/
```

> 系统包会安装 `/usr/bin/dialogue`，文档放在 `/usr/share/doc/dialogue/`。

### Cargo 安装

GitHub 项目名是 `dialogue`；crates.io 上包名是 **`dialogue-tui`**（`dialogue` 已被一个无关的 NNTP 库占用）。库名和二进制名仍然是 `dialogue`：

```bash
cargo install dialogue-tui
dialogue --version
```

### 从源码构建

```bash
git clone https://github.com/nasyt233/dialogue.git
cd dialogue
cargo build --release
install -m755 target/release/dialogue ~/.local/bin/dialogue
```

想用旧命令名替换脚本里的 `dialog`，可以在 shell 配置里加：

```bash
alias dialog=dialogue
```

如果 `~/.local/bin` 不在 `PATH`，把下面这行加入 shell 配置：

```bash
export PATH="$HOME/.local/bin:$PATH"
```

也可以直接把 `target/release/dialogue` 复制到任意 `PATH` 目录。

## 快速上手

```bash
dialogue                                        # 直接打开交互式演示 / 预览
dialogue help                                   # 同上（脚本里 stdout 非终端时输出文字帮助）
dialogue run "执行命令" "uname -a"
dialogue --title "title" --msgbox "你好" 30 20
dialogue -clear -yesno "确定与否"
dialogue --bg-color "red" -menu "菜单" --size "0 0 0" 1 "选项一" 2 "选项二"
dialogue menu "<color=red>名字</color>选择菜单" 小明 "选项小明"
dialogue menu "菜单2" 0 0 0 "1:这是1 2:这是2"   # 菜单简写
dialogue --backtitle "我的安装脚本" --title "确认" --yesno "继续吗？"
dialogue --input "请输入名字" 0 0 "小明"
dialogue --file "请选择或搜索文件" 0 0 "/root"
dialogue fold 请选择一个\n文件夹
dialogue date 请选择一个<color=#ffffff>日期</color>
dialogue time 请选择一个时间\:
```

和 shell 配合：

```bash
name=$(dialogue --input "请输入名字")
file=$(dialogue file "请选择一个文件")
if [ "$(dialogue yesno "是否正确")" = "true" ]; then
    echo "继续处理 $name / $file"
fi
tag=$(dialogue menu "菜单选择" 1 "这是1" 2 "这是2")

# dialog 的经典捕获写法也兼容：
name=$(dialogue --input "名字" 0 0 小明 2>&1 1>/dev/tty)
```

> 类型可以写成 `menu`、`--menu` 或 `-menu`；选项参数顺序不限。

## 对话框类型

| 类型 | 写法 | 说明 |
| --- | --- | --- |
| 消息框 | `msgbox "你好" [高 宽]` | 显示富文本 / 管道内容；Enter / Esc 关闭 |
| 是/否 | `yesno "确定吗"` | 输出 `true` / `false`；No 退出码 1，Esc 取消退出码 2 |
| 输入 | `input "提示" [高 宽] ["默认值"]` | 光标编辑、Home/End、Ctrl+U/K/W、粘贴 |
| 菜单 | `menu "提示" 标签 "描述" [标签 "描述"...]` | 支持 `--default-item`、数字/中文标签 |
| 菜单简写 | `menu "提示" 0 0 0 "1:描述 2:描述"` | 标签与描述用冒号分隔 |
| 文件 | `file "提示" [高 宽] [起始路径]` | 浏览、输入筛选、隐藏文件 Ctrl+H |
| 文件夹 | `fold "提示" [高 宽] [起始路径]` | Tab 到“选择此文件夹”按钮确认当前目录 |
| 日期 | `date "提示"` | 方向键选日、PgUp/PgDn 换月、Home 回今天 |
| 时间 | `time "提示"` | ←→ 切换时分秒，↑↓ / 滚轮调整，PgUp/PgDn 一次 ±5 |
| 进度 | `zip` / `dow` / `git "提示"` | 流式读取管道，显示实时日志和进度条 |
| 执行 | `run "提示" "命令"` | 运行 shell 命令，实时显示 stdout/stderr 与退出码 |
| 执行 | `echo "命令" \| dialogue run` | 从 stdin 读取要执行的命令 |

`date` 输出 `YYYY-MM-DD`，`time` 输出 `HH:MM:SS`。

### 菜单的两种写法

```bash
# 1) 标签、描述成对出现（whiptail / dialog 风格）
dialogue menu "菜单" 1 "这是1" 2 "这是2"

# 2) 冒号简写，适合从配置里拼一行
dialogue menu "菜单2" 0 0 0 "1:这是1 2:这是2"
```

简写形式会按空白拆成 `标签:描述`。描述中不能包含空格；需要空格时用第一种写法。

## 选项

| 选项 | 说明 |
| --- | --- |
| `--title "文本"` | 标题，支持颜色标记；默认按类型取“消息 / 确认 / 选择文件…” |
| `--backtitle "文本"` | 终端顶部横幅（dialog 兼容） |
| `--size "高 宽 [列表高]"` | 固定尺寸；`0 0`（或省略）自动调整，第三个数是菜单/列表高度 |
| `--bg-color "颜色"` | 背景色：颜色名、`#rrggbb`、`#rgb` 或 0–255 的 ANSI 色号 |
| `--clear` | 使用纯色清屏背景（默认有轻微渐变） |
| `--default-item TAG` | 菜单默认选中项 |
| `--ok-button` / `--cancel-button` | 自定义按钮文案 |
| `--defaultno` | yesno 默认选中“否” |
| `--no-cancel` | 隐藏取消按钮（文件/输入等） |
| `--help` / `--version` | 文本帮助 / 版本 |
| `dialogue` / `dialogue help` / `dialogue demo` | 打开交互式演示画廊 |

## 文本标记

```bash
dialogue msgbox '普通 <color=red>红色</color> <color=#ff8800>橙色</color> <b>粗体</b>'
```

| 标记 | 作用 |
| --- | --- |
| `<color=red>…</color>` | 前景色，支持颜色名、十六进制、ANSI 色号、`rgb(r,g,b)` |
| `<color=#rrggbb>…</color>` | 真彩色 |
| `<bg=blue>…</bg>` | 背景色 |
| `<b>` / `<bold>` | 粗体 |
| `<i>` / `<italic>` | 斜体 |
| `<u>` / `<underline>` | 下划线 |
| `<dim>` | 暗色 |
| `<reverse>` | 反色 |
| `<s>` | 删除线 |

颜色名包括：`red`、`green`、`yellow`、`blue`、`magenta`、`cyan`、`white`、`black`、`gray`、`orange`、`pink`、`violet`、`teal`、`aqua`、`gold`、`skyblue` 等，以及 `bright-red` 这类亮色名。嵌套标签按栈恢复上一个样式。

转义规则：

- `\n` 换行
- `\\n` 显示字面量 `\n`
- `\t` 变成四个空格
- `\:` 显示 `:`

## 执行命令

```bash
dialogue run "执行命令" "uname -a"
echo "uname -a" | dialogue run
```

`run` 会用 `/bin/sh -c` 执行命令，并自动合并 stdout 和 stderr（顺序保持），在进度框里实时显示输出、耗时和退出码。命令的 stdin 是关闭的，不会抢走对话框的键盘输入。关闭界面后不向 stdout 输出命令结果，方便作为“可视化运行器”使用；命令的退出码显示在界面底部。

Rust 库调用可拿到退出码：

```rust
let code = dialogue::run_command("执行命令", "make -j4")?;
println!("exit = {code:?}");
```

## 管道：保留原来的颜色

```bash
neofetch | dialogue msgbox 系统状态
uname -a | dialogue yesno 系统信息确认
ls --color=always -la | dialogue msgbox "目录"
```

`dialogue` 会把管道内容解析成终端屏幕（保留 SGR 真彩色 / 256 色、光标移动、清行等），显示在对话框里。内容过长时可以用 ↑↓、PgUp/PgDn、滚轮滚动；横向超出时可用 ←→ 或 Shift+滚轮。

## 流式进度框

```bash
tar -xzvf xxx.tar.gz 2>&1 | dialogue zip "正在解压"
unzip xxx.zip 2>&1        | dialogue zip "正在解压"
curl -o 1.tar.gz URL 2>&1 | dialogue dow "正在下载内容"
wget URL 2>&1             | dialogue dow "正在下载"
git clone 仓库地址 2>&1   | dialogue git "正在克隆仓库"
```

> **重要：进度命令通常把进度写到 stderr，请加 `2>&1`。** `git clone`、`curl`、`wget`、`tar -v` 默认都不会把进度写到 stdout，只写 `| dialogue` 时进度框收不到内容（界面会给出提示）。
> 静态内容（如 `neofetch`、`uname`、`ls`）走 stdout，不需要重定向。

别名：

- 解压/压缩：`zip`、`unzip`、`tar`、`7z`、`rar`、`compress`、`extract`、`pack`、`archive`
- 下载：`dow`、`download`、`curl`、`wget`、`aria2`、`aria2c`
- Git：`git`、`clone`、`gitclone`、`git-clone`

进度框会自动：

1. 在顶部显示当前提示和进度条；
2. 识别 `42%`、`Receiving objects: 45%`、`100%[====>]`、curl 表格行、aria2 百分比等信息；
3. 显示最新一行状态、已读取字节数和运行时间；
4. 在下方按原始 ANSI 颜色实时滚动日志；
5. 管道结束后保持界面，按 Enter / Esc / 关闭按钮返回。

没有百分比时（例如 `tar -xzvf`）会显示流动的不确定进度条。鼠标滚轮或 ↑↓ 可以回看日志；回到底部会自动恢复跟随。

> 管道只能看到输出，拿不到左侧命令的退出码。需要判断上游是否成功时，请用 `${PIPESTATUS[0]}`，或直接使用 `dialogue run "提示" "命令"`。

### 兼容 dialog 的 `2>&1 1>/dev/tty`

经典 dialog 脚本常这样捕获结果，同时让界面留在终端：

```bash
name=$(dialogue --input "名字" 0 0 小明 2>&1 1>/dev/tty)
```

当 stdout 是终端、stderr 被重定向时，`dialogue` 会把结果写到 stderr；当 stdout 被 `$()` 捕获时，结果写到 stdout。两种写法都能正常使用。

把命令的 stdout 重定向到终端、只把 stderr 送进进度框也是支持的：

```bash
git clone 仓库地址 2>&1 1>/dev/tty | dialogue git "正在克隆仓库"
```

## 与 dialog / whiptail 的兼容

支持的常见写法：

```bash
dialogue --title "提示" --msgbox "内容" 10 60
dialogue --yesno "继续？" 10 60
dialogue --inputbox "名字" 10 60 "默认值"
dialogue --menu "选择" 20 60 10 1 "选项一" 2 "选项二"
dialogue --calendar "日期" 0 0
dialogue --timebox "时间" 0 0
dialogue --clear --title "标题" --msgbox "内容" 0 0
dialogue --backtitle "安装向导" --title "确认" --yesno "继续？" 10 60
```

同时支持 `--input`、`--file`、`--fold`、`--date`、`--time` 等本项目的短名字，以及无前缀形式。`--backtitle` 会显示在屏幕顶部；`--stdout`、`--separate-output`、`--no-shadow` 等常见选项会被无害忽略；未知选项会给出警告。

与 whiptail/dialog 的行为差异：

- **结果输出到 stdout**（方便 `$(...)` 捕获），而不是 stderr；`yesno` 会显式输出 `true` / `false`。
- 取消（Esc）不输出，退出码为 2；是/否的“否”输出 `false`，退出码 1。
- 界面使用备用屏幕，退出后终端内容恢复。
- 绘制 UI 时会尝试使用 `/dev/tty`，因此命令替换和管道不会破坏界面。
- 支持 `result=$(dialogue ... 2>&1 1>/dev/tty)` 的 dialog 捕获写法。

退出码：确认 / 成功 `0`，否 `1`，取消 `2`，参数或终端错误 `3`。

## 键盘与鼠标

| 场景 | 操作 |
| --- | --- |
| 通用 | `Esc` 取消（消息框为关闭），`Tab` 在主体和按钮之间切换，`Enter` 确认 |
| 消息 / 管道 | `↑↓` `PgUp/PgDn` `Home/End` 滚动，`←→` 横向滚动 |
| 是/否 | `←→` / `Tab` 切换，`y` / `n` 快捷选择 |
| 输入 | 方向键、Home/End、Backspace/Delete、Ctrl+A/E/U/K/W、粘贴 |
| 菜单 / 文件 | `↑↓` 选择，`PgUp/PgDn` 翻页，`Home/End` 首尾 |
| 文件搜索 | 直接输入筛选，Backspace 删除；搜索为空时 Backspace 返回上级；Ctrl+H 显示隐藏文件 |
| 日期 | 方向键移动日期，PgUp/PgDn 换月，Home 今天 |
| 时间 | ←→ 切换时/分/秒，↑↓ 调整，PgUp/PgDn 一次 ±5 |
| 按钮 | 聚焦的按钮用琥珀色高亮并带 `▶ 按钮 ◀` 标记；`Tab` 循环切换 |
| 鼠标 | 点击按钮、列表行；点击已选中行等于确认；滚轮一次移动一行 / 一项 |

## 作为 Rust 库使用

项目同时提供 `lib`。发布的 crate 名称是 `dialogue-tui`，库名是 `dialogue`：

```toml
[dependencies]
dialogue-tui = "0.1"
# 或者本地路径依赖：
# dialogue-tui = { path = "../dialogue" }
```

最简单的调用：

```rust
use std::io;

fn main() -> io::Result<()> {
    dialogue::msgbox("你好，dialogue！")?;

    let name = dialogue::input("请输入名字", "小明")?.unwrap_or_default();
    if dialogue::yesno(format!("你好，{name}。继续吗？"))?.unwrap_or(false) {
        let choice = dialogue::menu("选择一项", [("1", "选项一"), ("2", "选项二")])?;
        let file = dialogue::file("选择文件", ".")?;
        let day = dialogue::date("选择日期")?;
        let at = dialogue::time("选择时间")?;
        let code = dialogue::run_command("执行命令", "uname -a")?;
        dialogue::msgbox(format!("{choice:?} {file:?} {day:?} {at:?} exit={code:?}"))?;
    }
    Ok(())
}
```

完整示例见 [`examples/lib_demo.rs`](examples/lib_demo.rs)，运行：

```bash
cargo run --example lib_demo
```

API 速查：

| 函数 | 返回 |
| --- | --- |
| `msgbox(text)` / `msgbox_with_title(title, text)` | `io::Result<()>` |
| `yesno(prompt)` | `io::Result<Option<bool>>`，`None` 为取消 |
| `input(prompt, default)` | `io::Result<Option<String>>` |
| `menu(prompt, items)` | `io::Result<Option<String>>`（选中标签） |
| `file(prompt, start)` / `folder(prompt, start)` | `io::Result<Option<PathBuf>>` |
| `date(prompt)` | `io::Result<Option<Date>>` |
| `time(prompt)` | `io::Result<Option<(u32, u32, u32)>>` |
| `run_command(prompt, command)` | `io::Result<Option<i32>>`（退出码，提前关闭为 `None`） |
| `show(config)` / `run_ui(config, preview, stream)` | 高级用法，使用 `Config` 或自己的终端循环 |

> 这些高层 API 会临时接管终端（raw mode、备用屏幕、鼠标捕获），调用期间会阻塞，返回前恢复终端。不要在其他 TUI 框架的绘制循环中途调用；需要嵌入自己的终端循环时使用 `Config` + `app::Dialog` + `canvas::Renderer`。

## 构建与测试

```bash
cargo build --release
cargo test                    # 单元测试 + CLI 集成测试
python3 tests/e2e.py          # 需要 pip install pyte，自动跑 pty 端到端测试

# 生成 deb/rpm/apk（需要先安装 nfpm）
bash packaging/build-packages.sh target/release/dialogue arm64 0.1.0 dist
```

GitHub Actions 会在 `v*` 标签上构建 Linux 静态 x86_64/aarch64，并自动生成 `.deb`、`.rpm`、`.apk`、tar.gz 和校验文件。macOS 可从源码构建（终端依赖 `/dev/tty` 和 `/bin/sh`）。

Release 构建启用了 `opt-level = "z"`、fat LTO、单 codegen unit 和 strip，当前 aarch64 单文件约 670 KiB。

## 项目结构

```
src/lib.rs      库入口、公共导出、文档示例
src/api.rs      高层库 API（msgbox / yesno / menu / run_command…）
src/main.rs     CLI 入口、演示模式、结果输出
src/cli.rs      dialog/whiptail 兼容解析
src/app.rs      对话框状态、布局、绘制、输入处理
src/demo.rs     dialogue help 的交互式演示
src/canvas.rs   双缓冲单元格渲染器
src/markup.rs   <color> 标记、换行、转义、折行
src/ansi.rs     管道输入的 ANSI 终端模拟器
src/color.rs    颜色解析、主题
src/date.rs     日历算法
src/stream.rs   进度框的 stdin 流读取
src/exec.rs     run 命令执行与 stdout/stderr 合并
src/tty.rs      备选屏幕 / raw mode / 鼠标捕获（Unix / Windows）
install.sh      一键安装脚本（默认 GitHub）
install.ps1     Windows PowerShell 安装脚本
packaging/      nfpm deb/rpm/apk 打包脚本
scripts/        截图生成脚本
.github/        CI 与 Release 工作流
```

## License

MIT © NAS油条 (nasyt) <sfsyt233@outlook.com>
