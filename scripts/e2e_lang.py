"""Start the release exe with `--lang en` and `--lang ja`, and see the titles of its OS windows.

The exe runs with LOCALAPPDATA under target/e2e/lang (kept between runs, see e2e_launch.py);
the layout file it writes there shows the child took the value. Keys go in by scancode once the
app has settled (see e2e_keys.py and e2e_palette.py). The expected titles come from
`locales/<lang>.toml`; for ja they are also checked to be `ヘルプ` and `設定`. For each language:
1. Ctrl+, puts `settings` in `[root]`. The layout file is then edited to put it in a
   `[[window]]`: an OS window titled `pane_settings` shows.
2. F1 in the keyboard window opens an OS window titled `help_title`; WM_CLOSE closes it.
3. Ctrl+Shift+P opens the palette in the keyboard window; Esc closes it.
4. Ctrl+Shift+P, `layout`, Enter opens an OS window titled `help_layout_history`; WM_CLOSE.
5. WM_CLOSE to the keyboard window ends the process with code 0.
Each window is shot to target/e2e/lang/<lang>-<name>.png for a look.
"""

import os
import subprocess
import sys
import time
import tomllib

from e2e_companions import SCAN_COMMA, VK_CONTROL, rect
from e2e_expression import SCAN_ESC, SCAN_F1, VK_SHIFT
from e2e_keys import bring_to_front, wait_settled
from e2e_launch import (
    EXE,
    ROOT,
    TITLE,
    WM_CLOSE,
    find,
    forget_workspace,
    layout_path,
    read_layout,
    root_views,
    unreached,
    user32,
    wait_for,
    wait_window,
    window_views,
)
from e2e_layout_history import close, command
from e2e_palette import SCAN_P, tap

BASE = ROOT / "target" / "e2e" / "lang"
LOCAL = BASE / "local"
PROBE = BASE / "probe.txt"
WITHIN = 2.0
FLOATING = '[root]\nview = "keyboard"\n\n[[window]]\nview = "settings"\n'
JAPANESE = {"help_title": "ヘルプ", "pane_settings": "設定"}


def catalog(language):
    with open(ROOT / "locales" / f"{language}.toml", "rb") as f:
        return tomllib.load(f)


def shoot(hwnd, name):
    """A screenshot of `hwnd` for a look; skipped where PIL is not installed."""
    try:
        from PIL import ImageGrab
    except ImportError:
        return "skipped (PIL is not installed)"
    path = BASE / f"{name}.png"
    ImageGrab.grab(bbox=rect(hwnd), all_screens=True).save(path)
    return path


def opened(pid, title, step):
    """The window titled `title` within WITHIN, or an error."""
    if not wait_for(lambda: find(pid, title), WITHIN):
        return None, f"{step}: no '{title}' window"
    return find(pid, title), None


def closed(pid, hwnd, title, step):
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
    if not wait_for(lambda: find(pid, title) is None, WITHIN):
        return f"{step}: the '{title}' window did not close"
    return None


def front(hwnd):
    if not bring_to_front(hwnd):
        return "the keyboard window did not come to the front"
    time.sleep(0.2)
    return None


def steps(language, pid, keyboard):
    """Steps 1 to 4 in `language`; returns an error or None."""
    words = catalog(language)
    error = unreached(LOCAL) or wait_settled(PROBE) or front(keyboard)
    if error:
        return error
    tap(SCAN_COMMA, (VK_CONTROL,))
    if not wait_for(lambda: "settings" in root_views(read_layout(LOCAL)), WITHIN):
        return f"1: Ctrl+, did not put settings in [root]: {read_layout(LOCAL)}"
    layout_path(LOCAL).write_text(FLOATING, encoding="utf-8")
    settings, error = opened(pid, words["pane_settings"], "1")
    if error:
        return f"{error}: {read_layout(LOCAL)}"
    if window_views(read_layout(LOCAL)) != [["settings"]]:
        return f"1: the settings are not in a [[window]]: {read_layout(LOCAL)}"
    time.sleep(0.5)
    print(f"1: Ctrl+, then [[window]] -> '{words['pane_settings']}': {shoot(settings, f'{language}-settings')}")

    error = front(keyboard)
    if error:
        return f"2: {error}"
    tap(SCAN_F1)
    help_window, error = opened(pid, words["help_title"], "2")
    if error:
        return error
    time.sleep(0.5)
    print(f"2: F1 -> '{words['help_title']}': {shoot(help_window, f'{language}-help')}")
    error = closed(pid, help_window, words["help_title"], "2")
    if error:
        return error

    error = front(keyboard)
    if error:
        return f"3: {error}"
    tap(SCAN_P, (VK_CONTROL, VK_SHIFT))
    time.sleep(0.8)
    print(f"3: Ctrl+Shift+P: {shoot(keyboard, f'{language}-palette')}")
    tap(SCAN_ESC)
    time.sleep(0.3)

    error = front(keyboard)
    if error:
        return f"4: {error}"
    command("layout")
    picker, error = opened(pid, words["help_layout_history"], "4")
    if error:
        return error
    time.sleep(0.5)
    print(f"4: Ctrl+Shift+P layout Enter -> '{words['help_layout_history']}': {shoot(picker, f'{language}-layout-history')}")
    return closed(pid, picker, words["help_layout_history"], "4")


def run(language):
    """One start of the exe in `language`; returns an error or None."""
    forget_workspace(LOCAL)
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE), "--lang", language], env=env)
    try:
        keyboard = wait_window(process)
        if keyboard is None:
            return f"no '{TITLE}' window (exit code {process.poll()})"
        return steps(language, process.pid, keyboard) or close(process, keyboard)
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()


def main():
    sys.stdout.reconfigure(line_buffering=True)
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    ja = catalog("ja")
    wrong = {k: ja[k] for k, v in JAPANESE.items() if ja[k] != v}
    if wrong:
        print(f"FAIL: ja.toml no longer has {JAPANESE}: {wrong}")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    for language in ("en", "ja"):
        print(f"--lang {language}")
        error = run(language)
        if error:
            print(f"FAIL: {language}: {error}")
            return 1
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
