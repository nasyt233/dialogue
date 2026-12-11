#!/usr/bin/env python3
"""End-to-end pseudo-terminal tests for dialogue.

Requires `pyte` (pip install pyte) to render the terminal output into a screen.
Set DIALOGUE_BIN to override the binary (default: target/debug/dialogue).
Run from the repository root: python3 tests/e2e.py
"""

import fcntl
import os
import pty
import select
import shutil
import signal
import struct
import sys
import tempfile
import termios
import time

try:
    import pyte
except ImportError:
    print("SKIP: pip install pyte 后才能运行端到端测试")
    sys.exit(0)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.environ.get("DIALOGUE_BIN", os.path.join(ROOT, "target/debug/dialogue"))
COLS, ROWS = 100, 40


class Session:
    def __init__(self, argv, stdout_file=None):
        self.stdout_file = stdout_file
        pid, fd = pty.fork()
        if pid == 0:
            os.environ["TERM"] = "xterm-256color"
            if stdout_file:
                out = os.open(stdout_file, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
                os.dup2(out, 1)
            try:
                os.execv(argv[0], argv)
            except Exception as exc:  # pragma: no cover
                os.write(2, repr(exc).encode())
                os._exit(127)
        self.pid = pid
        self.fd = fd
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
        self.screen = pyte.Screen(COLS, ROWS)
        self.stream = pyte.ByteStream(self.screen)
        self.raw = b""
        self.status = None

    def pump(self, timeout=0.3):
        end = time.time() + timeout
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
            self.raw += data
            self.stream.feed(data)

    def wait_text(self, text, timeout=4.0):
        end = time.time() + timeout
        while time.time() < end:
            self.pump(0.1)
            if any(text in line for line in self.screen.display):
                return True
        return False

    def display(self):
        return "\n".join(line.rstrip() for line in self.screen.display)

    def send(self, data):
        if isinstance(data, str):
            data = data.encode()
        os.write(self.fd, data)

    def close(self, timeout=3.0):
        end = time.time() + timeout
        while time.time() < end:
            self.pump(0.1)
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.status = os.waitstatus_to_exitcode(status)
                return self.status
        try:
            os.kill(self.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        _, status = os.waitpid(self.pid, 0)
        self.status = os.waitstatus_to_exitcode(status)
        return self.status


failures = []


def check(name, condition, detail=""):
    if condition:
        print(f"PASS  {name}")
    else:
        print(f"FAIL  {name}  {detail}")
        failures.append(name)


def with_session(argv, action, stdout_file=None, timeout=3.0):
    session = Session(argv, stdout_file=stdout_file)
    try:
        action(session)
        code = session.close(timeout)
    finally:
        try:
            os.close(session.fd)
        except OSError:
            pass
    return session, code


def test_help_gallery():
    def act(s):
        assert s.wait_text("交互式演示"), s.display()
        assert "效果预览" in s.display()
        s.send("q")
    _, code = with_session([BIN, "help"], act)
    check("help opens interactive gallery", code == 0, f"exit={code}")


def test_msgbox():
    def act(s):
        assert s.wait_text("你好"), s.display()
        s.send("\r")
    _, code = with_session([BIN, "--title", "title", "--msgbox", "你好", "20", "40"], act)
    check("msgbox confirms with Enter", code == 0, f"exit={code}")


def test_yesno_mouse(tmp):
    out = os.path.join(tmp, "yesno.out")

    def act(s):
        assert s.wait_text("确定与否"), s.display()
        row = next(y for y, line in enumerate(s.screen.display) if "是" in line and "否" in line)
        col = s.screen.display[row].index("否")
        s.send(f"\x1b[<0;{col + 1};{row + 1}M")
        time.sleep(0.2)
    session, code = with_session([BIN, "yesno", "确定与否"], act, stdout_file=out)
    text = open(out, encoding="utf-8").read()
    check("yesno mouse No outputs false", code == 1 and text.strip() == "false", f"exit={code} out={text!r}")


def test_input(tmp):
    out = os.path.join(tmp, "input.out")

    def act(s):
        assert s.wait_text("请输入名字"), s.display()
        s.send("\x15Alice\r")
    _, code = with_session([BIN, "--input", "请输入名字", "0", "0", "小明"], act, stdout_file=out)
    text = open(out, encoding="utf-8").read()
    check("input edits and outputs value", code == 0 and text.strip() == "Alice", f"exit={code} out={text!r}")


def test_menu(tmp):
    out = os.path.join(tmp, "menu.out")

    def act(s):
        assert s.wait_text("选项小明"), s.display()
        s.send("\x1b[B\r")
    _, code = with_session(
        [BIN, "menu", "菜单选择", "小明", "选项小明", "1", "这是1", "2", "这是2"],
        act,
        stdout_file=out,
    )
    text = open(out, encoding="utf-8").read()
    check("menu Down+Enter outputs tag", code == 0 and text.strip() == "1", f"exit={code} out={text!r}")


def test_compact_menu(tmp):
    out = os.path.join(tmp, "compact-menu.out")

    def act(s):
        assert s.wait_text("这是1"), s.display()
        s.send("\x1b[B\r")
    _, code = with_session(
        [BIN, "menu", "菜单2", "0", "0", "0", "1:这是1 2:这是2"],
        act,
        stdout_file=out,
    )
    text = open(out, encoding="utf-8").read()
    check("compact menu syntax", code == 0 and text.strip() == "2", f"exit={code} out={text!r}")


def test_run_command():
    def act(s):
        assert s.wait_text("hello-run"), s.display()
        assert s.wait_text("退出码 0"), s.display()
        s.send("\r")
    _, code = with_session(
        [BIN, "run", "执行命令", "printf 'hello-run\\n'"],
        act,
    )
    check("run executes command and shows exit status", code == 0, f"exit={code}")


def test_backtitle():
    def act(s):
        assert s.wait_text("BACKTITLE-TEST"), s.display()
        s.send("\x1b")
    _, code = with_session(
        [BIN, "--backtitle", "BACKTITLE-TEST", "--msgbox", "内容"],
        act,
    )
    check("backtitle is displayed", code == 0, f"exit={code}")


def test_wheel_step():
    out = os.path.join(os.environ.get("TMPDIR", "/tmp"), "dialogue-wheel.out")

    def act(s):
        assert s.wait_text("选项一"), s.display()
        s.send("\x1b[<65;30;10M")
        time.sleep(0.15)
        s.send("\r")
    session, code = with_session(
        [BIN, "menu", "选择", "1", "选项一", "2", "选项二", "3", "选项三"],
        act,
        stdout_file=out,
    )
    text = open(out, encoding="utf-8").read()
    check("wheel moves exactly one row", code == 0 and text.strip() == "2", f"exit={code} out={text!r}")


def test_dialog_redirect_idiom():
    script = f"v=$({BIN} --input '请输入名字' 0 0 小明 2>&1 1>/dev/tty); echo GOT=$v"

    def act(s):
        assert s.wait_text("请输入名字"), s.display()
        s.send("\r")
        assert s.wait_text("GOT=小明"), s.display()
    _, code = with_session(["/bin/bash", "-c", script], act, timeout=8)
    check("dialog 2>&1 1>/dev/tty idiom", code == 0, f"exit={code}")


def test_progress():
    script = (
        "{ printf '  %% Total    %% Received %% Xferd  Average Speed\\n'; "
        "for p in 0 25 50 75 100; do "
        "printf '\\r%3d  100M  %3d %3dM    0     0   2.0M      0  0:00:05  0:00:05 --:--:--' $p $p $p; "
        "sleep 0.12; done; echo; echo '下载完成'; } "
        f"| {BIN} dow '正在下载内容'"
    )

    def act(s):
        assert s.wait_text("正在下载内容"), s.display()
        time.sleep(1.0)
        s.pump(0.4)
        screen = s.display()
        assert "100%" in screen, screen
        assert "下载完成" in screen, screen
        s.send("\x1b")
    _, code = with_session(["/bin/bash", "-c", script], act)
    check("download progress streams and closes", code == 0, f"exit={code}")


def test_command_substitution(tmp):
    script = f"v=$({BIN} --input '请输入名字' 0 0 小明); echo GOT=$v"

    def act(s):
        assert s.wait_text("请输入名字"), s.display()
        s.send("\r")
        assert s.wait_text("GOT=小明"), s.display()
    _, code = with_session(["/bin/bash", "-c", script], act, timeout=8)
    check("stdout capture keeps UI on /dev/tty", code == 0, f"exit={code}")


def main():
    if not os.path.exists(BIN):
        print(f"找不到 {BIN}，请先 cargo build")
        return 1
    tmp = tempfile.mkdtemp(prefix="dialogue-e2e-")
    try:
        test_help_gallery()
        test_msgbox()
        test_yesno_mouse(tmp)
        test_input(tmp)
        test_menu(tmp)
        test_compact_menu(tmp)
        test_run_command()
        test_backtitle()
        test_wheel_step()
        test_dialog_redirect_idiom()
        test_progress()
        test_command_substitution(tmp)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    if failures:
        print(f"\n{len(failures)} test(s) failed: {', '.join(failures)}")
        return 1
    print("\nAll e2e tests passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
