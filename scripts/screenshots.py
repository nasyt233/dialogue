#!/usr/bin/env python3
"""Generate README screenshots from the real terminal UI.

Requires: pip install pyte pillow
Run from the repository root: python3 scripts/screenshots.py
"""
import fcntl
import os
import pty
import re
import select
import signal
import struct
import sys
import termios
import time
import unicodedata
from pathlib import Path

import pyte
from PIL import Image, ImageDraw, ImageFont
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
BIN = os.environ.get("DIALOGUE_BIN", str(ROOT / "target/release/dialogue"))
OUT = ROOT / "docs" / "images"
FONT_PATH = "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc"
FONT_SIZE = 20
CELL_H = 28
PAD = 22

FONT = ImageFont.truetype(FONT_PATH, FONT_SIZE, index=1)
FALLBACK_PATH = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
FALLBACK = ImageFont.truetype(FALLBACK_PATH, FONT_SIZE)
CELL_W = max(1, round(FONT.getlength("M")))


def _cmap(path, index=None):
    font = TTFont(path, fontNumber=index or 0)
    return {cp for table in font["cmap"].tables for cp in table.cmap}


PRIMARY_CMAP = _cmap(FONT_PATH, 1)
FALLBACK_CMAP = _cmap(FALLBACK_PATH)


def font_for(char):
    cp = ord(char)
    if cp in PRIMARY_CMAP:
        return FONT, False
    if cp in FALLBACK_CMAP:
        return FALLBACK, True
    return FONT, False

COLORS = {
    "default": None,
    "black": "#000000",
    "red": "#cd0000",
    "green": "#00cd00",
    "brown": "#cdcd00",
    "yellow": "#cdcd00",
    "blue": "#0000ee",
    "magenta": "#cd00cd",
    "cyan": "#00cdcd",
    "white": "#e5e5e5",
    "brightblack": "#7f7f7f",
    "brightred": "#ff0000",
    "brightgreen": "#00ff00",
    "brightyellow": "#ffff00",
    "brightblue": "#5c5cff",
    "brightmagenta": "#ff00ff",
    "brightcyan": "#00ffff",
    "brightwhite": "#ffffff",
}


class ScreenCapture:
    def __init__(self, argv, cols=100, rows=30, env=None):
        self.cols, self.rows = cols, rows
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        pid = os.fork()
        if pid == 0:
            os.close(master)
            os.setsid()
            fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
            os.dup2(slave, 0)
            os.dup2(slave, 1)
            os.dup2(slave, 2)
            if slave > 2:
                os.close(slave)
            os.environ["TERM"] = "xterm-256color"
            os.environ.pop("NO_COLOR", None)
            if env:
                os.environ.update(env)
            try:
                os.execv(argv[0], argv)
            except Exception as exc:  # pragma: no cover
                os.write(2, repr(exc).encode())
                os._exit(127)
        os.close(slave)
        self.pid = pid
        self.fd = master
        self.screen = pyte.Screen(cols, rows)
        self.stream = pyte.ByteStream(self.screen)
        self.status = None

    def pump(self, seconds=0.3):
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([self.fd], [], [], max(0, end - time.time()))
            if not ready:
                break
            try:
                data = os.read(self.fd, 65536)
            except OSError:
                break
            if not data:
                break
            self.stream.feed(data)

    def wait_for(self, text, timeout=6.0):
        end = time.time() + timeout
        while time.time() < end:
            self.pump(0.1)
            if any(text in line for line in self.screen.display):
                return True
        return False

    def send(self, data):
        if isinstance(data, str):
            data = data.encode()
        os.write(self.fd, data)

    def close(self):
        try:
            os.kill(self.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            os.waitpid(self.pid, 0)
        except ChildProcessError:
            pass
        try:
            os.close(self.fd)
        except OSError:
            pass


def color(value, default):
    if not value or value == "default":
        return default
    if value.startswith("#"):
        return value
    if re.fullmatch(r"[0-9a-fA-F]{6}", value):
        return "#" + value
    return COLORS.get(value.lower(), default)


def cell_width(char):
    if not char:
        return 1
    if unicodedata.combining(char):
        return 0
    return 2 if unicodedata.east_asian_width(char) in "WF" else 1


def render(screen, path):
    cols, rows = screen.columns, screen.lines
    width = cols * CELL_W + PAD * 2
    height = rows * CELL_H + PAD * 2
    image = Image.new("RGB", (width, height), "#05080f")
    draw = ImageDraw.Draw(image)

    # Backgrounds first.
    for y in range(rows):
        for x in range(cols):
            cell = screen.buffer[y][x]
            fg = color(cell.fg, "#e2e8f0")
            bg = color(cell.bg, "#080d18")
            if cell.reverse:
                fg, bg = bg, fg
            w = cell_width(cell.data)
            if w == 0:
                continue
            x0 = PAD + x * CELL_W
            y0 = PAD + y * CELL_H
            draw.rectangle(
                [x0, y0, x0 + w * CELL_W - 1, y0 + CELL_H - 1],
                fill=bg,
            )

    # Then glyphs, so backgrounds never cover text.
    for y in range(rows):
        x = 0
        while x < cols:
            cell = screen.buffer[y][x]
            ch = cell.data or " "
            w = cell_width(ch)
            if w == 0:
                x += 1
                continue
            fg = color(cell.fg, "#e2e8f0")
            bg = color(cell.bg, "#080d18")
            if cell.reverse:
                fg, bg = bg, fg
            x0 = PAD + x * CELL_W
            y0 = PAD + y * CELL_H
            if ch != " ":
                font, fallback = font_for(ch)
                if fallback:
                    draw.text(
                        (x0 + CELL_W / 2, y0 + CELL_H / 2),
                        ch,
                        font=font,
                        fill=fg,
                        anchor="mm",
                        stroke_width=1 if cell.bold else 0,
                        stroke_fill=fg,
                    )
                else:
                    draw.text(
                        (x0, y0 + CELL_H / 2),
                        ch,
                        font=font,
                        fill=fg,
                        anchor="lm",
                        stroke_width=1 if cell.bold else 0,
                        stroke_fill=fg,
                    )
            if cell.underscore:
                draw.line([x0, y0 + CELL_H - 3, x0 + w * CELL_W - 2, y0 + CELL_H - 3], fill=fg)
            if cell.strikethrough:
                draw.line([x0, y0 + CELL_H // 2, x0 + w * CELL_W - 2, y0 + CELL_H // 2], fill=fg)
            x += max(1, w)

    draw.rectangle(
        [PAD - 1, PAD - 1, width - PAD, height - PAD],
        outline="#24324a",
    )
    OUT.mkdir(parents=True, exist_ok=True)
    image.save(path, optimize=True)
    print(f"wrote {path} ({image.width}x{image.height})")


def capture(name, argv, cols, rows, ready, after=None, exit_key=None):
    cap = ScreenCapture(argv, cols=cols, rows=rows)
    try:
        if not cap.wait_for(ready):
            print(f"warning: {name}: did not see {ready!r}", file=sys.stderr)
            print("\n".join(cap.screen.display), file=sys.stderr)
        if after:
            time.sleep(after)
            cap.pump(0.4)
        render(cap.screen, OUT / f"{name}.png")
        if exit_key:
            cap.send(exit_key)
            cap.pump(0.15)
    finally:
        cap.close()


def main():
    if not os.path.exists(BIN):
        print(f"missing binary: {BIN}", file=sys.stderr)
        return 1
    os.makedirs(OUT, exist_ok=True)

    capture(
        "help-gallery",
        [BIN, "help"],
        110,
        38,
        "交互式演示",
        after=0.3,
        exit_key="q",
    )
    capture(
        "menu",
        [
            BIN,
            "--backtitle",
            "dialogue · 菜单演示",
            "menu",
            "菜单2",
            "0",
            "0",
            "0",
            "1:这是1 2:这是2 3:这是3",
        ],
        100,
        28,
        "这是1",
        after=0.2,
        exit_key=b"\x1b",
    )
    capture(
        "run",
        [
            BIN,
            "run",
            "执行命令",
            "printf '\\033[36mOS: '; uname -s; printf '\\033[0m\\n'; "
            "printf 'CPU: '; uname -m; printf '\\n\\n\\033[1;32m命令执行完成\\033[0m\\n'",
        ],
        100,
        28,
        "退出码 0",
        after=0.3,
        exit_key="\r",
    )

    script = (
        "{ printf '  %% Total    %% Received %% Xferd  Average Speed   Time\\n'; "
        "for p in 0 12 28 41 57 72 86 95 100; do "
        "printf '\\r%4d  100M  %4d %dM    0     0   2.4M      0  0:00:41  0:00:30  0:00:11' $p $p $p; "
        "sleep 0.12; done; "
        "printf '\\n\\n\\033[1;32m下载完成：1.tar.gz\\033[0m\\n'; } "
        f"| {BIN} dow '正在下载内容'"
    )
    capture(
        "progress",
        ["/bin/bash", "-c", script],
        100,
        30,
        "下载完成",
        after=0.4,
        exit_key="\r",
    )
    capture(
        "msgbox",
        [
            BIN,
            "--backtitle",
            "dialogue · 消息框",
            "--title",
            "欢迎使用",
            "--msgbox",
            "这是新的现代对话框。\n支持鼠标、滚轮和真彩色。",
            "0",
            "0",
        ],
        90,
        24,
        "这是新的现代对话框",
        after=0.2,
        exit_key="\r",
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
