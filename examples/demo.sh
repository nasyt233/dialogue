#!/usr/bin/env bash
# dialogue 全功能演示。用 DIALOGUE_BIN 指定二进制，默认从 PATH 中查找。
# 运行： ./examples/demo.sh

set -euo pipefail

DIALOGUE="${DIALOGUE_BIN:-dialogue}"
if ! command -v "$DIALOGUE" >/dev/null 2>&1 && [ ! -x "$DIALOGUE" ]; then
    echo "找不到 dialogue，请先 cargo build --release 并把它加入 PATH，"
    echo "或设置 DIALOGUE_BIN=/path/to/dialogue。"
    exit 1
fi

pause() {
    printf '\n\n按 Enter 继续下一项演示…'
    read -r _
}

clear
"$DIALOGUE" --backtitle "dialogue 全功能演示" --title "dialogue" \
    --msgbox "你好！这是一个现代、支持鼠标和滚轮的 shell 对话框。\n\n按 Enter 或 Esc 关闭。" 0 0
pause

"$DIALOGUE" -clear -yesno "确定要继续演示吗？" || true
pause

name=$("$DIALOGUE" --input "请输入你的名字" 0 0 "小明")
"$DIALOGUE" msgbox "你好，${name:-匿名}！" 0 0
pause

choice=$("$DIALOGUE" menu \
    "<color=red>名字</color>选择菜单" \
    1 "这是 1" \
    2 "这是 2" \
    3 "这是 3")
"$DIALOGUE" --title "选择结果" --msgbox "你选择了：$choice" 0 0
pause

# 菜单简写：标签与描述用冒号分隔
compact=$("$DIALOGUE" menu "菜单简写" 0 0 0 "1:这是1 2:这是2" || true)
"$DIALOGUE" msgbox "简写菜单选择了：${compact:-无}" 0 0
pause

"$DIALOGUE" --bg-color "red" --title "red 主题" \
    -menu "菜单" --size "0 0 0" 1 "选项一" 2 "选项二"
pause

file=$("$DIALOGUE" --file "请选择或搜索文件" 0 0 "${HOME:-/root}")
[ -n "$file" ] && "$DIALOGUE" msgbox "文件：$file" 0 0
pause

folder=$("$DIALOGUE" fold '请选择一个\n文件夹' "${HOME:-/root}")
[ -n "$folder" ] && "$DIALOGUE" msgbox "文件夹：$folder" 0 0
pause

day=$("$DIALOGUE" date '请选择一个<color=#ffffff>日期</color>')
[ -n "$day" ] && "$DIALOGUE" msgbox "日期：$day" 0 0
pause

clock=$("$DIALOGUE" time '请选择一个时间\:')
[ -n "$clock" ] && "$DIALOGUE" msgbox "时间：$clock" 0 0
pause

# 命令执行：实时看到 stdout / stderr / 退出码
"$DIALOGUE" run "执行命令" "printf 'OS: '; uname -s; printf '\\nCPU: '; uname -m; sleep 0.2; printf '\\n完成!\\n'"
pause

# 管道输入：保留原始 ANSI 颜色
printf '\033[38;2;80;200;255m  ◈ Ubuntu 24.04\033[0m\n' \
       '\033[38;2;255;170;80m  CPU aarch64\033[0m\n' \
       '\033[38;2;160;255;160m  Shell bash\033[0m\n' \
    | "$DIALOGUE" msgbox 系统状态
pause

# 模拟解压进度（真实场景把花括号部分换成：tar -xzvf 包.tar.gz 2>&1）
# 注意：tar / curl / wget / git 的进度通常写到 stderr，真实使用时需要 2>&1。
{
    printf '\033[36m正在解压 archive.tar.gz\033[0m\n'
    for f in src/main.rs src/app.rs src/canvas.rs README.md; do
        printf '  \033[32minflating:\033[0m %s\n' "$f"
        sleep 0.2
    done
    printf '\033[1;32m✓ 解压完成\033[0m\n'
} | "$DIALOGUE" zip "正在解压"
pause

# 模拟下载进度（真实场景：curl -o 1.tar.gz URL 2>&1 | dialogue dow "正在下载"）
{
    printf '  %% Total    %% Received %% Xferd  Average Speed   Time\n'
    for p in 0 9 18 27 36 45 54 63 72 81 90 100; do
        printf '\r%4d  100M  %4d %dM    0     0   2.4M      0  0:00:41  0:00:30'
        sleep 0.1
    done
    printf '\n\033[1;32m下载完成：1.tar.gz\033[0m\n'
} | "$DIALOGUE" dow "正在下载"
pause

# 模拟 git clone 进度
{
    printf '\033[33mCloning into "dialogue"...\033[0m\n'
    for p in 10 30 50 70 90 100; do
        printf '\rReceiving objects: %3d%% (%d/700), 1.2 MiB' "$p" $((p * 7))
        sleep 0.15
    done
    printf '\nResolving deltas: 100%% (42/42), done.\n\033[1;32m✓ 克隆完成\033[0m\n'
} | "$DIALOGUE" git "正在克隆仓库"
pause

"$DIALOGUE" --title "完成" --msgbox "演示结束，感谢使用 dialogue！\n\n运行 dialogue help 打开交互式演示画廊。" 0 0
clear
