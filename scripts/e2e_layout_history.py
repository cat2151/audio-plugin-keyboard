"""Keep a layout at exit, reset it, and choose it again from the layout history by real keys.

The exe runs with LOCALAPPDATA under target/e2e/layout-history (kept between runs, see
e2e_launch.py); the layout file it writes there shows the child took the value. Before the runs
the kept layouts under `layouts` are removed file by file. Keys go in by scancode once the app
has settled (see e2e_keys.py and e2e_palette.py).
1. The layout file is edited to the keyboard, the piano and the history in `[root]` and the
   settings in a `[[window]]`: the OS window `設定` shows. After the app has closed, `layouts`
   holds one layout, that one.
2. Started again with it, ↓ in the `設定` window down to its last row and Enter reset the layout:
   the file has the default layout and `設定` closes.
3. Ctrl+Shift+P, `layout`, Enter opens the OS window `レイアウト履歴`, owned by the keyboard
   window. ↓↓ selects the kept layout: `設定` shows again while the file still has the default
   layout. F2, `dream`, Enter names it in its file and the list stays open; Enter keeps it: the
   list closes and the file has the piano, the history and `設定`.
4. After the app has closed and started again, it opens with that layout. The list opened again,
   ↓ to the default layout closes `設定`; WM_CLOSE to the list brings `設定` back and leaves the
   file as it was.
"""

import os
import subprocess
import sys
import time
import tomllib

from e2e_companions import KEYEVENTF_EXTENDEDKEY, VK_CONTROL
from e2e_expression import VK_SHIFT
from e2e_keys import bring_to_front, wait_settled
from e2e_launch import (
    EXE,
    EXIT_TIMEOUT,
    GW_OWNER,
    ROOT,
    TITLE,
    WM_CLOSE,
    find,
    forget_workspace,
    is_default,
    layout_path,
    read_layout,
    root_views,
    unreached,
    user32,
    wait_for,
    wait_window,
    window_views,
)
import e2e_palette
from e2e_palette import SCAN_ENTER, SCAN_P, tap

BASE = ROOT / "target" / "e2e" / "layout-history"
LOCAL = BASE / "local"
PROBE = BASE / "probe.txt"
KEPT = LOCAL / "audio-plugin-keyboard" / "layouts"
WITHIN = 2.0
SETTINGS = "設定"
LIST = "レイアウト履歴"
NAME = "dream"
USED = ["keyboard", "piano", "history"]
USED_TEXT = (
    '[root]\ncolumn = [{ view = "keyboard" }, { view = "piano" }, { view = "history" }]\n\n'
    '[[window]]\nview = "settings"\n'
)
SCAN_DOWN = 0x50
SCAN_F2 = 0x3C
SCANS = {**e2e_palette.SCANS, "t": 0x14, "y": 0x15}
# More than the settings' rows: ↓ stops at the last one, the reset.
SETTINGS_ROWS = 16


def kept():
    """The kept layouts as (file name, table); a file that does not parse has None."""
    if not KEPT.is_dir():
        return []
    found = []
    for path in sorted(KEPT.glob("*.toml")):
        try:
            found.append((path.name, tomllib.loads(path.read_text(encoding="utf-8"))))
        except (OSError, tomllib.TOMLDecodeError):
            found.append((path.name, None))
    return found


def used(layout):
    return root_views(layout) == USED and window_views(layout) == [["settings"]]


def forget_kept():
    """Removes the kept layouts, file by file."""
    if KEPT.is_dir():
        for path in KEPT.iterdir():
            if path.is_file():
                path.unlink()


def start():
    """The process and its keyboard window, or (process, None)."""
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    return process, wait_window(process)


def close(process, hwnd):
    """WM_CLOSE to the keyboard window; returns an error or None."""
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
    try:
        code = process.wait(timeout=EXIT_TIMEOUT)
    except subprocess.TimeoutExpired:
        return f"still running {EXIT_TIMEOUT:.0f} s after WM_CLOSE"
    return None if code == 0 else f"exit code {code}"


def open_list(pid, hwnd):
    """Ctrl+Shift+P `layout` Enter in the keyboard window; the list's window, or an error."""
    if not bring_to_front(hwnd):
        return None, "the keyboard window did not come to the front"
    time.sleep(0.2)
    command("layout")
    if not wait_for(lambda: find(pid, LIST), WITHIN):
        return None, f"no '{LIST}' window within {WITHIN:.0f} s of Ctrl+Shift+P layout Enter"
    picker = find(pid, LIST)
    if not wait_for(lambda: user32.GetWindow(picker, GW_OWNER) == hwnd, WITHIN):
        return None, f"the keyboard window does not own the '{LIST}' window"
    if not bring_to_front(picker):
        return None, f"the '{LIST}' window did not come to the front"
    time.sleep(0.2)
    return picker, None


def down():
    tap(SCAN_DOWN, flags=KEYEVENTF_EXTENDEDKEY)


def typed(text):
    for letter in text:
        tap(SCANS[letter])


def command(query):
    """Ctrl+Shift+P, the query, Enter."""
    tap(SCAN_P, (VK_CONTROL, VK_SHIFT))
    time.sleep(0.3)
    typed(query)
    time.sleep(0.2)
    tap(SCAN_ENTER)


def keep_run(pid, hwnd):
    """Step 1; returns an error or None."""
    error = unreached(LOCAL) or wait_settled(PROBE)
    if error:
        return error
    layout_path(LOCAL).write_text(USED_TEXT, encoding="utf-8")
    if not wait_for(lambda: find(pid, SETTINGS) and used(read_layout(LOCAL)), WITHIN):
        return f"1: the edit did not open '{SETTINGS}': {read_layout(LOCAL)}"
    print(f"1: edit -> {USED} in [root], '{SETTINGS}' window")
    return None


def choose_run(pid, hwnd):
    """Steps 2 and 3; returns an error or None."""
    error = wait_settled(PROBE)
    if error:
        return error
    if not wait_for(lambda: find(pid, SETTINGS), 10.0) or not used(read_layout(LOCAL)):
        return f"2: at start the layout is {read_layout(LOCAL)}"
    if not bring_to_front(find(pid, SETTINGS)):
        return f"2: the '{SETTINGS}' window did not come to the front"
    time.sleep(0.2)
    for _ in range(SETTINGS_ROWS):
        down()
    tap(SCAN_ENTER)
    if not wait_for(lambda: is_default(read_layout(LOCAL)) and not find(pid, SETTINGS), WITHIN):
        return f"2: ↓ to the last row and Enter did not reset: {read_layout(LOCAL)}"
    holding = [name for name, table in kept() if used(table)]
    if not holding:
        return f"2: no kept layout holds {USED}: {[name for name, _ in kept()]}"
    print(f"2: reset -> the default layout; kept {len(kept())}, with {USED}: {holding}")

    picker, error = open_list(pid, hwnd)
    if error:
        return f"3: {error}"
    down()
    down()
    if not wait_for(lambda: find(pid, SETTINGS), WITHIN):
        return f"3: ↓↓ did not show the kept layout's '{SETTINGS}' window"
    time.sleep(1.0)
    if not is_default(read_layout(LOCAL)):
        return f"3: the preview was written: {read_layout(LOCAL)}"
    print(f"3: '{LIST}' owned by the keyboard window; ↓↓ -> '{SETTINGS}', file unchanged")
    tap(SCAN_F2)
    time.sleep(0.3)
    typed(NAME)
    tap(SCAN_ENTER)
    named = lambda: [n for n, table in kept() if (table or {}).get("name") == NAME]
    if not wait_for(named, WITHIN):
        return f"3: F2 {NAME} Enter did not name a kept layout: {kept()}"
    if not find(pid, LIST):
        return "3: the list closed when it was named"
    time.sleep(0.3)
    tap(SCAN_ENTER)
    if not wait_for(lambda: not find(pid, LIST), WITHIN):
        return f"3: Enter did not close the '{LIST}' window"
    if not wait_for(lambda: used(read_layout(LOCAL)), WITHIN):
        return f"3: Enter did not keep the chosen layout: {read_layout(LOCAL)}"
    print(f"3: F2 {NAME} Enter -> {named()}; Enter -> {USED} in the file, kept {len(kept())}")
    return None


def reopen_run(pid, hwnd):
    """Step 4; returns an error or None."""
    error = wait_settled(PROBE)
    if error:
        return error
    if not wait_for(lambda: find(pid, SETTINGS), 10.0) or not used(read_layout(LOCAL)):
        return f"4: after the restart the layout is {read_layout(LOCAL)}"
    written = layout_path(LOCAL).read_text(encoding="utf-8")
    print(f"4: restart -> {USED} in [root], '{SETTINGS}' window")
    picker, error = open_list(pid, hwnd)
    if error:
        return f"4: {error}"
    down()
    if not wait_for(lambda: not find(pid, SETTINGS), WITHIN):
        return f"4: ↓ to the default layout did not close '{SETTINGS}'"
    user32.PostMessageW(picker, WM_CLOSE, 0, 0)
    if not wait_for(lambda: not find(pid, LIST) and find(pid, SETTINGS), WITHIN):
        return f"4: WM_CLOSE to the list did not bring '{SETTINGS}' back"
    time.sleep(1.0)
    if layout_path(LOCAL).read_text(encoding="utf-8") != written:
        return f"4: the file changed while the list was open: {read_layout(LOCAL)}"
    print(f"4: ↓ -> no '{SETTINGS}'; WM_CLOSE to the list -> '{SETTINGS}' back, file unchanged")
    return None


def main():
    sys.stdout.reconfigure(line_buffering=True)
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    forget_kept()
    process = None
    try:
        for steps in (keep_run, choose_run, reopen_run):
            process, hwnd = start()
            if hwnd is None:
                print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
                return 1
            error = steps(process.pid, hwnd) or close(process, hwnd)
            if error:
                print(f"FAIL: {error}")
                return 1
            if steps is keep_run:
                tables = kept()
                if len(tables) != 1 or not used(tables[0][1]):
                    print(f"FAIL: 1: after the exit the kept layouts are {tables}")
                    return 1
                print(f"1: exit -> kept {tables[0][0]}")
        print("PASS")
        return 0
    finally:
        if process is not None and process.poll() is None:
            process.kill()
            process.wait()


if __name__ == "__main__":
    sys.exit(main())
