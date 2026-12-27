"""Choose a layout preset from the command palette by real keys, and watch the file and the windows.

The exe runs with LOCALAPPDATA under target/e2e/layout-preset (kept between runs, see
e2e_launch.py); the layout file it writes there shows the child took the value. Keys go in by
scancode once the app has settled (see e2e_keys.py and e2e_palette.py). The presets are the
repository's layout-presets.toml, which an exe inside the repository reads from disk.
1. At start the file has the default layout. Ctrl+Shift+P, `layout preset`, Enter opens the OS
   window `レイアウトプリセット`, owned by the keyboard window. ↓↓↓↓ selects `鍵盤と設定`: the
   keyboard window grows wider and keeps its corner while the file still has the default
   layout. Enter closes the list and the file has the settings beside the default panes in
   `[root]`.
2. After the app has closed and started again, the file still has them, the keyboard window is
   the only OS window and has the size it was left at. The list opened again, ↓↓ to `鍵盤だけ`
   makes the keyboard window narrower and lower; Esc closes the list, brings the window back to its size and
   leaves the layout as it was.
"""

import os
import subprocess
import sys
import time

from e2e_companions import KEYEVENTF_EXTENDEDKEY, SCAN_ESCAPE, VK_CONTROL, rect
from e2e_expression import VK_SHIFT
from e2e_keys import bring_to_front, wait_settled
from e2e_launch import (
    EXE,
    EXIT_TIMEOUT,
    GW_OWNER,
    ROOT,
    TITLE,
    WM_CLOSE,
    client_size,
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
    windows,
)
import e2e_layout_history
from e2e_palette import SCAN_ENTER, SCAN_P, tap

BASE = ROOT / "target" / "e2e" / "layout-preset"
LOCAL = BASE / "local"
PROBE = BASE / "probe.txt"
WITHIN = 2.0
LIST = "レイアウトプリセット"
QUERY = "layout preset"
SCANS = {**e2e_layout_history.SCANS, " ": 0x39}
SCAN_DOWN = 0x50
# Rows of the list: 0 is the layout before preview, then the presets in the file's order.
TO_KEYBOARD_ALONE = 2
TO_SETTINGS = 4
CHOSEN = ["chain", "keyboard", "settings"]
# A resize lands on whole physical pixels after the scale factor; more than this is a change.
SLACK = 4


def chosen(layout):
    return root_views(layout) == CHOSEN and not window_views(layout)


def near(a, b):
    return all(abs(x - y) <= SLACK for x, y in zip(a, b))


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


def down(times):
    for _ in range(times):
        tap(SCAN_DOWN, flags=KEYEVENTF_EXTENDEDKEY)


def open_list(pid, hwnd):
    """Ctrl+Shift+P, the query, Enter in the keyboard window; the list's window, or an error."""
    if not bring_to_front(hwnd):
        return None, "the keyboard window did not come to the front"
    time.sleep(0.2)
    tap(SCAN_P, (VK_CONTROL, VK_SHIFT))
    time.sleep(0.3)
    for letter in QUERY:
        tap(SCANS[letter])
    time.sleep(0.2)
    tap(SCAN_ENTER)
    if not wait_for(lambda: find(pid, LIST), WITHIN):
        return None, f"no '{LIST}' window within {WITHIN:.0f} s of Ctrl+Shift+P {QUERY} Enter"
    picker = find(pid, LIST)
    if not wait_for(lambda: user32.GetWindow(picker, GW_OWNER) == hwnd, WITHIN):
        return None, f"the keyboard window does not own the '{LIST}' window"
    if not bring_to_front(picker):
        return None, f"the '{LIST}' window did not come to the front"
    time.sleep(0.2)
    return picker, None


def choose_run(pid, hwnd):
    """Step 1; returns an error or None."""
    error = unreached(LOCAL) or wait_settled(PROBE)
    if error:
        return error
    if not is_default(read_layout(LOCAL)):
        return f"1: at start the layout is {read_layout(LOCAL)}"
    before, corner = client_size(hwnd), rect(hwnd)[:2]
    written = layout_path(LOCAL).read_text(encoding="utf-8")
    _, error = open_list(pid, hwnd)
    if error:
        return f"1: {error}"
    down(TO_SETTINGS)
    if not wait_for(lambda: client_size(hwnd)[0] > before[0] + SLACK, WITHIN):
        return f"1: ↓{TO_SETTINGS} did not widen the keyboard window: {before} -> {client_size(hwnd)}"
    time.sleep(1.0)
    if layout_path(LOCAL).read_text(encoding="utf-8") != written:
        return f"1: the preview was written: {read_layout(LOCAL)}"
    if not near(rect(hwnd)[:2], corner):
        return f"1: the keyboard window moved: {corner} -> {rect(hwnd)[:2]}"
    print(f"1: '{LIST}' owned by the keyboard window; ↓{TO_SETTINGS} -> {before} -> "
          f"{client_size(hwnd)} at {corner}, file unchanged")
    tap(SCAN_ENTER)
    if not wait_for(lambda: not find(pid, LIST), WITHIN):
        return f"1: Enter did not close the '{LIST}' window"
    if not wait_for(lambda: chosen(read_layout(LOCAL)), WITHIN):
        return f"1: Enter did not keep the preset: {read_layout(LOCAL)}"
    print(f"1: Enter -> {CHOSEN} in [root]")
    return None


def reopen_run(pid, hwnd, left):
    """Step 2; returns an error or None."""
    error = wait_settled(PROBE)
    if error:
        return error
    if not chosen(read_layout(LOCAL)):
        return f"2: after the restart the layout is {read_layout(LOCAL)}"
    # Untitled: winit's "Winit Thread Event Target" window.
    titles = [title for _, title in windows(pid) if title]
    if titles != [TITLE]:
        return f"2: after the restart the OS windows are {titles}"
    size = client_size(hwnd)
    if not near(size, left):
        return f"2: after the restart the keyboard window is {size}, left at {left}"
    print(f"2: restart -> {CHOSEN} in [root], only '{TITLE}', {size}")
    picker, error = open_list(pid, hwnd)
    if error:
        return f"2: {error}"
    written = layout_path(LOCAL).read_text(encoding="utf-8")
    down(TO_KEYBOARD_ALONE)
    smaller = lambda: all(now < was - SLACK for now, was in zip(client_size(hwnd), size))
    if not wait_for(smaller, WITHIN):
        return f"2: ↓↓ to the keyboard alone did not shrink the window: {size} -> {client_size(hwnd)}"
    shrunk = client_size(hwnd)
    if layout_path(LOCAL).read_text(encoding="utf-8") != written:
        return f"2: the preview was written: {read_layout(LOCAL)}"
    tap(SCAN_ESCAPE)
    if not wait_for(lambda: not find(pid, LIST), WITHIN):
        return f"2: Esc did not close the '{LIST}' window"
    if not wait_for(lambda: near(client_size(hwnd), size), WITHIN):
        return f"2: Esc did not bring the window back: {size} -> {shrunk} -> {client_size(hwnd)}"
    time.sleep(1.0)
    if not chosen(read_layout(LOCAL)):
        return f"2: the layout changed after Esc: {read_layout(LOCAL)}"
    print(f"2: ↓↓ -> {shrunk}; Esc -> {client_size(hwnd)}, {CHOSEN} still in [root]")
    return None


def main():
    sys.stdout.reconfigure(line_buffering=True)
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    process = None
    try:
        process, hwnd = start()
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        error = choose_run(process.pid, hwnd)
        left = client_size(hwnd)
        error = error or close(process, hwnd)
        if error:
            print(f"FAIL: {error}")
            return 1
        process, hwnd = start()
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window after the restart (exit code {process.poll()})")
            return 1
        error = reopen_run(process.pid, hwnd, left) or close(process, hwnd)
        if error:
            print(f"FAIL: {error}")
            return 1
        print("PASS")
        return 0
    finally:
        if process is not None and process.poll() is None:
            process.kill()
            process.wait()


if __name__ == "__main__":
    sys.exit(main())
