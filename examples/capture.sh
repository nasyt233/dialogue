#!/usr/bin/env bash
# 通过命令替换读取 dialogue 的结果。
set -euo pipefail
DIALOGUE="${DIALOGUE_BIN:-dialogue}"

name=$("$DIALOGUE" --input "请输入名字" 0 0 "小明")
file=$("$DIALOGUE" file "请选择一个文件")
yesno=""
yesno=$("$DIALOGUE" yesno "是否正确" || true)
menu=$("$DIALOGUE" menu "菜单选择" 1 "这是1" 2 "这是2" || true)
compact=$("$DIALOGUE" menu "菜单简写" 0 0 0 "1:这是1 2:这是2" || true)

echo "名字: $name"
echo "文件: $file"
echo "确认: $yesno"
echo "菜单: $menu"
echo "简写菜单: $compact"
