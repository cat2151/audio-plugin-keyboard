"""The `--companions` step of e2e_keys.py: the settings and piano panes by their keys.

Checks, with the keyboard window in front, from the app's `layout-auto.toml`: the keyboard is
alone at start; Ctrl+, adds the settings pane, Ctrl+. adds, removes and adds the piano pane,
each within a second; no other OS window opens, the keyboard window stays the foreground
window and grows to hold them. The pads are checked after this with both panes open.
`settings_keys` then moves the key focus with F6: to the piano, where `z` sounds, and to the
settings, where it does not; Right turns the recording range to Loop (seen in `status.json`)
and Esc closes the settings pane, after which `z` sounds again.
"""

import ctypes
import ctypes.wintypes as wintypes
import json
import time

from e2e_launch import (
    ROOT,
    client_size,
    read_layout,
    root_views,
    user32,
    wait_for,
    window_views,
    windows,
)

SHOTS = ROOT / "target" / "e2e" / "keys"
WAIT = 1.0
VK_CONTROL = 0x11
SCAN_COMMA = 0x33
SCAN_PERIOD = 0x34
SCAN_RIGHT = 0x4D
SCAN_ESCAPE = 0x01
SCAN_F6 = 0x40
KEYEVENTF_EXTENDEDKEY = 0x0001
LOUD = 0.01
QUIET = 0.001


def rect(hwnd):
    r = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return (r.left, r.top, r.right, r.bottom)


def shoot(hwnd, name):
    """A screenshot of `hwnd` for a look; skipped where PIL is not installed."""
    try:
        from PIL import ImageGrab
    except ImportError:
        return "skipped (PIL is not installed)"
    path = SHOTS / f"{name}.png"
    ImageGrab.grab(bbox=rect(hwnd), all_screens=True).save(path)
    return path


def tapper(send, key_input, scancode, keyup):
    def tap(scan, ctrl=False, flags=0):
        down = [key_input(vk=VK_CONTROL)] if ctrl else []
        up = [key_input(vk=VK_CONTROL, flags=keyup)] if ctrl else []
        send(
            *down,
            key_input(scan=scan, flags=scancode | flags),
            key_input(scan=scan, flags=scancode | flags | keyup),
            *up,
        )

    return tap


def in_root(local, view):
    return view in root_views(read_layout(local))


def check(local, pid, keyboard, send, key_input, scancode, keyup):
    """Returns an error message or None."""
    tap = tapper(send, key_input, scancode, keyup)
    if not wait_for(lambda: read_layout(local) is not None):
        return "no layout-auto.toml was written"
    time.sleep(0.5)
    layout = read_layout(local)
    if root_views(layout) != ["keyboard"] or window_views(layout):
        return f"the layout at start is not the keyboard alone: {layout}"
    start = client_size(keyboard)
    # winit's untitled "Winit Thread Event Target" window is there from the start.
    before = set(windows(pid))
    tap(SCAN_COMMA, ctrl=True)
    if not wait_for(lambda: in_root(local, "settings"), WAIT):
        return "Ctrl+, did not add the settings pane"
    for want in (True, False, True):
        tap(SCAN_PERIOD, ctrl=True)
        if not wait_for(lambda: in_root(local, "piano") == want, WAIT):
            return f"Ctrl+. did not {'add' if want else 'remove'} the piano pane"
    others = [t for h, t in set(windows(pid)) - before]
    if others:
        return f"other OS windows opened: {others}"
    if user32.GetForegroundWindow() != keyboard:
        return "a pane took the focus from the keyboard window"
    grown = client_size(keyboard)
    if grown[0] <= start[0] or grown[1] <= start[1]:
        return f"the keyboard window did not grow for the panes: {start} -> {grown}"
    print(f"panes {root_views(read_layout(local))}, window {start} -> {grown}")
    return None


def sounds(probe, send, key_input, scancode, keyup, scan_z):
    """Whether `z` makes a peak > LOUD within 0.3 s; waits for silence after."""
    probe.wait_peak(lambda p: p < QUIET, 2.0)
    send(key_input(scan=scan_z, flags=scancode))
    loud = probe.wait_peak(lambda p: p > LOUD, 0.3)
    send(key_input(scan=scan_z, flags=scancode | keyup))
    probe.wait_peak(lambda p: p < QUIET, 2.0)
    return loud is not None


def recording_range(local):
    path = local / "audio-plugin-keyboard" / "status.json"
    try:
        return json.loads(path.read_text(encoding="utf-8"))["settings"]["range"]
    except (OSError, ValueError, KeyError):
        return None


def settings_keys(local, probe, scan_z, send, key_input, scancode, keyup):
    """Returns an error message or None."""
    tap = tapper(send, key_input, scancode, keyup)
    z = lambda: sounds(probe, send, key_input, scancode, keyup, scan_z)
    tap(SCAN_F6)
    time.sleep(0.2)
    if not z():
        return "after F6 (the piano) z did not sound"
    tap(SCAN_F6)
    time.sleep(0.2)
    if z():
        return "after F6 F6 (the settings) z still sounded"
    before = recording_range(local)
    tap(SCAN_RIGHT, flags=KEYEVENTF_EXTENDEDKEY)
    if not wait_for(lambda: "Loop" in json.dumps(recording_range(local)), 3.0):
        return f"Right on the range row did not make it Loop: {before} -> {recording_range(local)}"
    print(f"settings pane: Right turned the range {before} -> {recording_range(local)}")
    tap(SCAN_ESCAPE)
    if not wait_for(lambda: not in_root(local, "settings"), WAIT):
        return "Esc did not close the settings pane"
    time.sleep(0.2)
    if not z():
        return "after Esc closed the settings pane z did not sound"
    print("F6: z sounds on the piano, not on the settings; Esc closes the settings")
    return None
