"""Close the keyboard and start it again: it resumes where it was left.

Run 1 (from a new keyboard): Ctrl+Shift+N, Down, Enter create a Drum container; Up is pressed
on it (the drum pads keep their notes); Ctrl+, adds the settings pane (seen in
`layout-auto.toml`); the keyboard window is moved; WM_CLOSE ends the app with exit code 0.
Run 2 (same LOCALAPPDATA): the keyboard window opens where it was moved, at the size it had,
and the settings pane is still in `layout-auto.toml` a second after the start; `z` plays the kick (GM 36, the drum container is still selected) and is heard; Left
selects the other container, whose `z` plays C4 on another lane, so both containers came back.
The UMP words and peaks come from the probe file, as in e2e_keys.py.
"""

import ctypes
import ctypes.wintypes as wintypes
import os
import subprocess
import sys
import time

import e2e_containers
from e2e_companions import KEYEVENTF_EXTENDEDKEY, VK_CONTROL
from e2e_expression import VK_SHIFT
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    READY_TIMEOUT,
    SCAN_Z,
    Probe,
    bring_to_front,
    check,
    full_view,
    key_input,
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
    read_layout,
    root_views,
    user32,
    wait_for,
    wait_window,
)

LOCAL = ROOT / "target" / "e2e" / "persist" / "local"
PROBE = ROOT / "target" / "e2e" / "persist" / "probe.txt"
SCAN_UP = 0x48
SCAN_COMMA = 0x33
# Where run 1 moves the keyboard window, in physical pixels from the screen's corner.
MOVED = (137, 111)
SWP_NOSIZE = 0x0001
SWP_NOZORDER = 0x0004
SWP_NOACTIVATE = 0x0010
# The keyboard window's client size at the end of run 1.
SIZE = None


def tap(scan, modifiers=(), flags=0):
    down = [key_input(vk=vk) for vk in modifiers]
    up = [key_input(vk=vk, flags=KEYEVENTF_KEYUP) for vk in reversed(modifiers)]
    send(
        *down,
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | flags),
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | flags | KEYEVENTF_KEYUP),
        *up,
    )


def settle(probe, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        probe.lines()
        time.sleep(0.02)


def corner(hwnd):
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    return rect.left, rect.top


def held_z(probe):
    """Plays `z` and checks it is heard; returns an error or None."""
    return check(
        "key z",
        probe,
        lambda: send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE)),
        lambda: send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP)),
    )


def played(probe):
    """(lane, pitch) of every Note On so far."""
    return [
        (lane, w >> 8 & 0x7F)
        for _, lane, w in probe.words
        if w & 0xFFF00000 == e2e_containers.NOTE_ON and w & 0x7F
    ]


def first_run(process, hwnd, probe):
    full_view()
    tap(0x31, (VK_CONTROL, VK_SHIFT))  # N
    time.sleep(0.3)
    tap(e2e_containers.SCAN_DOWN, flags=KEYEVENTF_EXTENDEDKEY)
    tap(e2e_containers.SCAN_ENTER)
    settle(probe, e2e_containers.OPEN)
    tap(SCAN_UP, flags=KEYEVENTF_EXTENDEDKEY)
    tap(SCAN_COMMA, (VK_CONTROL,))
    if not wait_for(lambda: "settings" in root_views(read_layout(LOCAL))):
        return "Ctrl+, did not add the settings pane"
    user32.SetWindowPos(
        hwnd, None, *MOVED, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
    )
    time.sleep(0.3)
    global SIZE
    SIZE = client_size(hwnd)
    print(f"run 1: drum container, Up, settings open, keyboard moved to {corner(hwnd)}, {SIZE}")
    return None


def second_run(process, hwnd, probe):
    at = corner(hwnd)
    if any(abs(a - m) > 2 for a, m in zip(at, MOVED)):
        return f"the keyboard window opened at {at}, not where it was moved {MOVED}"
    if client_size(hwnd) != SIZE:
        return f"the keyboard window opened at {client_size(hwnd)}, not {SIZE} as it was left"
    # The app writes the layout it opened with by then, if it differs from the file.
    time.sleep(1.0)
    if "settings" not in root_views(read_layout(LOCAL)):
        return f"the settings pane is not open again: {read_layout(LOCAL)}"
    print(f"run 2: keyboard at {at}, {SIZE}, settings pane open")
    error = held_z(probe)
    if error:
        return error
    settle(probe, 0.2)
    if [p for _, p in played(probe)] != [36]:
        return f"z played {played(probe)}, not the kick [36] of the drum container"
    drum_lane = played(probe)[0][0]
    # The other container's chain opens after the first frame.
    settle(probe, e2e_containers.OPEN)
    tap(e2e_containers.SCAN_LEFT, flags=KEYEVENTF_EXTENDEDKEY)
    time.sleep(0.2)
    error = held_z(probe)
    if error:
        return error
    settle(probe, 0.2)
    after = played(probe)[1:]
    if [p for _, p in after] != [60] or after[0][0] == drum_lane:
        return f"after Left, z played {after}, not C4 on a lane other than {drum_lane}"
    print(f"z: kick on lane {drum_lane}; Left then z: C4 on lane {after[0][0]}")
    return None


def run(step):
    """Launches the app, runs `step(process, hwnd, probe)`, closes it; returns an error or None."""
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE)], env=env)
    probe = Probe(PROBE)
    try:
        hwnd = wait_window(process)
        if hwnd is None:
            return f"no '{TITLE}' window (exit code {process.poll()})"
        deadline = time.monotonic() + READY_TIMEOUT
        while probe.pad is None and time.monotonic() < deadline:
            probe.lines()
            time.sleep(0.05)
        if not bring_to_front(hwnd):
            return "the keyboard window did not come to the front"
        time.sleep(0.2)
        error = step(process, hwnd, probe)
        if error:
            return error
        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        try:
            code = process.wait(timeout=EXIT_TIMEOUT)
        except subprocess.TimeoutExpired:
            return f"still running {EXIT_TIMEOUT:.0f} s after WM_CLOSE"
        return None if code == 0 else f"exit code {code}"
    finally:
        probe.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def main():
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    # Physical pixels, as GetWindowRect and SetWindowPos use.
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    user32.SetWindowPos.argtypes = [
        wintypes.HWND,
        wintypes.HWND,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        wintypes.UINT,
    ]
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    for name, step in [("run 1", first_run), ("run 2", second_run)]:
        error = run(step)
        if error:
            print(f"FAIL: {name}: {error}")
            return 1
    saved = LOCAL / "audio-plugin-keyboard"
    print(f"saved: {sorted(p.name for p in saved.iterdir() if p.is_file())}")
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
