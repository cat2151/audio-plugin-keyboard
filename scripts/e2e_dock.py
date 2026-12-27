"""Drive the dock by keys and by `layout-auto.toml`, and watch the file and the OS windows.

The exe runs with LOCALAPPDATA under target/e2e/dock (kept between runs, see e2e_launch.py);
the layout file it writes there shows the child took the value. The keys go in once the app
has settled (see e2e_keys.py).
1. At start the only window is the keyboard window and the file has the
   default layout: `chain` and `keyboard`.
2. Ctrl+. puts `piano` in `[root]` within a second and the window grows taller; Ctrl+.
   takes it out again and the window is back to its height.
3. Ctrl+. then F6 (the key focus to the piano) then Ctrl+F6 puts piano in `folded_tabs`.
4. The file is written with the piano in a `[[window]]`: an OS window `Piano` owned by the
   keyboard window shows within a second; WM_CLOSE to it closes it and `piano` is back in
   `[root]`.
5. After the app has closed and started again, it opens with the layout of 4: the piano in
   `[root]`, no `Piano` window, the keyboard window at the size it was left.
"""

import ctypes
import os
import subprocess
import sys
import time

from e2e_companions import SCAN_F6, SCAN_PERIOD, VK_CONTROL
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    bring_to_front,
    key_input,
    send,
    wait_settled,
)
from e2e_launch import (
    EXE,
    EXIT_TIMEOUT,
    GW_OWNER,
    ROOT,
    TITLE,
    WM_CLOSE,
    client_size,
    find,
    folded,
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

LOCAL = ROOT / "target" / "e2e" / "dock" / "local"
PROBE = ROOT / "target" / "e2e" / "dock" / "probe.txt"
WITHIN = 1.0
PIANO = "Piano"
FLOATING = '[root]\nview = "keyboard"\n\n[[window]]\nview = "piano"\n'


def tap(scan, ctrl=False):
    down = [key_input(vk=VK_CONTROL)] if ctrl else []
    up = [key_input(vk=VK_CONTROL, flags=KEYEVENTF_KEYUP)] if ctrl else []
    send(
        *down,
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE),
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP),
        *up,
    )


def timed(test, timeout=WITHIN):
    """Seconds until `test` holds, or None after `timeout`."""
    start = time.monotonic()
    held = wait_for(test, timeout)
    took = time.monotonic() - start
    return took if held and took <= timeout else None


def in_root(view):
    return view in root_views(read_layout(LOCAL))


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


def first_run(pid, hwnd):
    """Steps 1 to 4; returns an error or None."""
    error = unreached(LOCAL) or wait_settled(PROBE)
    if error:
        return error
    # Untitled: winit's "Winit Thread Event Target" window.
    shown = [t for _, t in windows(pid) if t]
    layout = read_layout(LOCAL)
    if shown != [TITLE] or not is_default(layout):
        return f"1: at start the windows are {shown}, the layout {layout}"
    print(f"1: windows {shown}, views {root_views(layout)}")
    if not bring_to_front(hwnd):
        return "the keyboard window did not come to the front"
    height = client_size(hwnd)[1]
    tap(SCAN_PERIOD, ctrl=True)
    took = timed(lambda: in_root("piano"))
    if took is None:
        return "2: Ctrl+. did not put the piano in [root] within a second"
    if not wait_for(lambda: client_size(hwnd)[1] > height, WITHIN):
        return f"2: the window did not grow taller than {height}"
    print(f"2: Ctrl+. -> piano in [root] after {took:.2f} s, height {height} -> {client_size(hwnd)[1]}")
    tap(SCAN_PERIOD, ctrl=True)
    took = timed(lambda: not in_root("piano"))
    if took is None:
        return "2: Ctrl+. did not take the piano out of [root] within a second"
    if not wait_for(lambda: client_size(hwnd)[1] == height, WITHIN):
        return f"2: the window is {client_size(hwnd)[1]} high, not back to {height}"
    print(f"2: Ctrl+. -> piano out after {took:.2f} s, height back to {height}")
    tap(SCAN_PERIOD, ctrl=True)
    if not wait_for(lambda: in_root("piano"), WITHIN):
        return "3: Ctrl+. did not put the piano in [root] again"
    tap(SCAN_F6)
    time.sleep(0.2)
    tap(SCAN_F6, ctrl=True)
    took = timed(lambda: folded(read_layout(LOCAL), "piano"))
    if took is None:
        return f"3: F6, Ctrl+F6 did not fold the piano: {read_layout(LOCAL)}"
    print(f"3: F6, Ctrl+F6 -> piano in folded_tabs after {took:.2f} s")
    layout_path(LOCAL).write_text(FLOATING, encoding="utf-8")
    took = timed(lambda: find(pid, PIANO))
    if took is None:
        return "4: no Piano window within a second of the edit"
    piano = find(pid, PIANO)
    if not wait_for(lambda: user32.GetWindow(piano, GW_OWNER) == hwnd, WITHIN):
        return "4: the keyboard window does not own the Piano window"
    if not wait_for(lambda: window_views(read_layout(LOCAL)) == [["piano"]], WITHIN):
        return f"4: the file does not hold the piano's window: {read_layout(LOCAL)}"
    print(f"4: edit -> Piano window after {took:.2f} s, owned by the keyboard window")
    user32.PostMessageW(piano, WM_CLOSE, 0, 0)
    if not wait_for(lambda: find(pid, PIANO) is None, WITHIN):
        return "4: WM_CLOSE did not close the Piano window"
    docked = lambda: in_root("piano") and not window_views(read_layout(LOCAL))
    took = timed(docked)
    if took is None:
        return f"4: the piano is not back in [root]: {read_layout(LOCAL)}"
    print(f"4: WM_CLOSE -> no Piano window, piano in [root] after {took:.2f} s")
    return None


def second_run(pid, hwnd, size):
    """Step 5; returns an error or None."""
    time.sleep(1.5)
    layout = read_layout(LOCAL)
    if not in_root("piano") or window_views(layout):
        return f"5: the layout after the restart is {layout}"
    if find(pid, PIANO):
        return "5: a Piano window opened at the restart"
    if client_size(hwnd) != size:
        return f"5: the keyboard window opened at {client_size(hwnd)}, not {size}"
    print(f"5: restart -> piano in [root], no Piano window, keyboard window {size}")
    return None


def main():
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    # Physical pixels for the window sizes.
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    process = None
    try:
        for run in (first_run, second_run):
            process, hwnd = start()
            if hwnd is None:
                print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
                return 1
            if run is first_run:
                error = run(process.pid, hwnd)
                size = client_size(hwnd)
            else:
                error = run(process.pid, hwnd, size)
            error = error or close(process, hwnd)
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
