"""Open the keyboard window twice as large through `layout-auto.toml` and play the grown pads.

The exe runs with LOCALAPPDATA under target/e2e/scale (kept between runs, see e2e_launch.py).
1. A first run at the default size writes `[main]` to the layout file and the `z` pad's
   center to the probe file; the app is closed.
2. `[main]` is written back with its width and height doubled and the app starts again. PASS
   when the keyboard window's client area is at least 1.8 times as wide and as high, the `z`
   pad's center has moved at least 1.5 times as far from the client area's top left (the pads
   grew), and a key press and a mouse press on the moved `z` pad each sound and stop as in
   e2e_keys.py. A screenshot goes to target/e2e/scale.png for a look.
"""

import ctypes
import ctypes.wintypes as wintypes
import os
import subprocess
import sys
import time

from e2e_companions import rect
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP,
    READY_TIMEOUT,
    SCAN_Z,
    Probe,
    bring_to_front,
    check,
    key_input,
    mouse_input,
    send,
)
from e2e_launch import (
    EXE,
    EXIT_TIMEOUT,
    ROOT,
    TITLE,
    WM_CLOSE,
    client_size,
    forget_workspace,
    layout_path,
    read_layout,
    user32,
    wait_for,
    wait_window,
)

E2E = ROOT / "target" / "e2e" / "scale"
LOCAL = E2E / "local"
PROBE = E2E / "probe.txt"
SHOT = ROOT / "target" / "e2e" / "scale.png"
GROWN = 1.8
PAD_MOVED = 1.5


def start():
    """The process, its keyboard window or None, and a probe on a fresh probe file."""
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE)], env=env)
    return process, wait_window(process), Probe(PROBE)


def pad_center(probe):
    """The `z` pad's last center once the window has settled, or None."""
    deadline = time.monotonic() + READY_TIMEOUT
    while probe.pad is None and time.monotonic() < deadline:
        probe.lines()
        time.sleep(0.05)
    time.sleep(1.0)
    probe.lines()
    return probe.pad


def close(process, hwnd):
    """WM_CLOSE to the keyboard window; returns an error or None."""
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
    try:
        code = process.wait(timeout=EXIT_TIMEOUT)
    except subprocess.TimeoutExpired:
        return f"still running {EXIT_TIMEOUT:.0f} s after WM_CLOSE"
    return None if code == 0 else f"exit code {code}"


def first_run(process, hwnd, probe):
    """Step 1; returns (error or None, client size, pad center, `[main]`)."""
    pad = pad_center(probe)
    if pad is None:
        return "1: no pad line in the probe file", None, None, None
    if not wait_for(lambda: "main" in (read_layout(LOCAL) or {})):
        return f"1: no [main] in {layout_path(LOCAL)}", None, None, None
    main = read_layout(LOCAL)["main"]
    size = client_size(hwnd)
    print(f"1: default window {size}, z pad at {pad}, [main] {main}")
    return close(process, hwnd), size, pad, main


def second_run(process, hwnd, probe, size, pad):
    """Step 2; returns an error or None."""
    grown = pad_center(probe)
    now = client_size(hwnd)
    print(f"2: window {now}, z pad at {grown}")
    if now[0] < size[0] * GROWN or now[1] < size[1] * GROWN:
        return f"2: the window is {now}, not {GROWN} times {size}"
    if grown is None or min(g / p for g, p in zip(grown, pad)) < PAD_MOVED:
        return f"2: the z pad is at {grown}, not {PAD_MOVED} times as far as {pad}"
    if not bring_to_front(hwnd):
        return "2: the keyboard window did not come to the front"
    time.sleep(0.2)
    error = check(
        "key z",
        probe,
        lambda: send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE)),
        lambda: send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP)),
    )
    if error:
        return error
    point = wintypes.POINT(round(grown[0]), round(grown[1]))
    user32.ClientToScreen(hwnd, ctypes.byref(point))
    user32.SetCursorPos(point.x, point.y)
    time.sleep(0.1)
    error = check(
        "mouse on z",
        probe,
        lambda: send(mouse_input(MOUSEEVENTF_LEFTDOWN)),
        lambda: send(mouse_input(MOUSEEVENTF_LEFTUP)),
    )
    if error:
        return error
    # Off the pads, so the shot shows none of them hovered.
    user32.SetCursorPos(0, 0)
    time.sleep(0.3)
    try:
        from PIL import ImageGrab
    except ImportError:
        print("2: screenshot skipped (PIL is not installed)")
        return None
    ImageGrab.grab(bbox=rect(hwnd), all_screens=True).save(SHOT)
    print(f"2: screenshot {SHOT}")
    return None


def doubled(main):
    keys = ("x", "y", "width", "height")
    x, y, width, height = (main[k] for k in keys)
    lines = [f"{k} = {v}" for k, v in zip(keys, (x, y, width * 2, height * 2))]
    return "[main]\n" + "\n".join(lines) + '\n\n[root]\nview = "keyboard"\n'


def main():
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    # Physical pixels, as the app writes the pad position.
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    process = probe = None
    try:
        process, hwnd, probe = start()
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        error, size, pad, main = first_run(process, hwnd, probe)
        probe.close()
        if error:
            print(f"FAIL: {error}")
            return 1
        layout_path(LOCAL).write_text(doubled(main), encoding="utf-8")
        process, hwnd, probe = start()
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        error = second_run(process, hwnd, probe, size, pad) or close(process, hwnd)
        if error:
            print(f"FAIL: {error}")
            return 1
        print("PASS")
        return 0
    finally:
        if probe is not None:
            probe.close()
        if process is not None and process.poll() is None:
            process.kill()
            process.wait()


if __name__ == "__main__":
    sys.exit(main())
