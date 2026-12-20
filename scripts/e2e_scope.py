"""Open the oscilloscope, Lissajous and spectrum panes from the settings pane, and play with
them open.

The exe runs with LOCALAPPDATA under target/e2e/scope (see e2e_launch.py) and writes its
probe there.
1. Ctrl+, opens the settings; F6 sends the keys to it, so z no longer sounds.
2. On the settings, ↓ to the last row then ↑ (スペクトラムアナライザ) and Enter puts `spectrum`
   in `[root]`; ↑ (リサジュー) and Enter puts `lissajous` there too, and ↑ (オシロスコープ)
   and Enter `oscilloscope`.
3. F6 until z sounds; z held for HOLD seconds: the probe's peaks stay above QUIET, no
   callback is later than GAP times the usual interval, and no record is lost. Meanwhile the
   window is saved to target/e2e/scope.png for a look.
"""

import ctypes
import os
import statistics
import subprocess
import sys
import time

from e2e_companions import KEYEVENTF_EXTENDEDKEY, SCAN_COMMA, SCAN_F6, rect, tapper
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    LOUD,
    QUIET,
    READY_TIMEOUT,
    SCAN_Z,
    Probe,
    bring_to_front,
    key_input,
    send,
)
from e2e_launch import (
    EXE,
    EXIT_TIMEOUT,
    ROOT,
    TITLE,
    WM_CLOSE,
    forget_workspace,
    read_layout,
    root_views,
    user32,
    wait_for,
    wait_window,
)

E2E = ROOT / "target" / "e2e"
LOCAL = E2E / "scope" / "local"
PROBE = E2E / "scope" / "probe.txt"
SHOT = E2E / "scope.png"
WITHIN = 1.0
HOLD = 1.5
GAP = 3.0
SCAN_UP = 0x48
SCAN_DOWN = 0x50
SCAN_ENTER = 0x1C
ROWS = 16

tap = tapper(send, key_input, KEYEVENTF_SCANCODE, KEYEVENTF_KEYUP)


def arrow(scan):
    tap(scan, flags=KEYEVENTF_EXTENDEDKEY)


def shoot(hwnd):
    """The window saved to SHOT for a look; skipped where PIL is not installed."""
    try:
        from PIL import ImageGrab
    except ImportError:
        return "skipped (PIL is not installed)"
    ImageGrab.grab(bbox=rect(hwnd), all_screens=True).save(SHOT)
    return SHOT


def in_root(view):
    return view in root_views(read_layout(LOCAL))


def sounds(probe):
    """Whether a tap of z makes a peak > LOUD; waits for silence after."""
    probe.wait_peak(lambda p: p < QUIET, 2.0)
    send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE))
    loud = probe.wait_peak(lambda p: p > LOUD, 0.3)
    send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP))
    probe.wait_peak(lambda p: p < QUIET, 2.0)
    return loud is not None


def open_panes(probe):
    """Steps 1 and 2; returns an error or None."""
    tap(SCAN_COMMA, ctrl=True)
    if not wait_for(lambda: in_root("settings"), WITHIN):
        return "1: Ctrl+, did not add the settings pane"
    tap(SCAN_F6)
    time.sleep(0.2)
    if sounds(probe):
        return "1: after F6 z still sounds, so the settings do not have the keys"
    print("1: Ctrl+, F6 -> the settings have the keys")
    for _ in range(ROWS):
        arrow(SCAN_DOWN)
    for view, row in (
        ("spectrum", "スペクトラムアナライザ"),
        ("lissajous", "リサジュー"),
        ("oscilloscope", "オシロスコープ"),
    ):
        arrow(SCAN_UP)
        time.sleep(0.1)
        tap(SCAN_ENTER)
        if not wait_for(lambda: in_root(view), WITHIN):
            return f"2: Enter on {row} did not add {view}: {read_layout(LOCAL)}"
    print(f"2: views {root_views(read_layout(LOCAL))}")
    return None


def peaks(lines):
    """(micros, peak) of the peak lines, and whether a record was lost."""
    found = [tuple(map(float, l.split()[1:3])) for _, l in lines if l.startswith("peak ")]
    return found, any(l.startswith("lost ") for _, l in lines)


def play(probe, hwnd):
    """Step 3; returns an error or None."""
    for _ in range(4):
        tap(SCAN_F6)
        time.sleep(0.2)
        if sounds(probe):
            break
    else:
        return "3: no pane F6 reached plays z"
    probe.lines()
    send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE))
    if probe.wait_peak(lambda p: p > LOUD, 0.3) is None:
        send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP))
        return "3: z did not sound"
    lines = []
    started = time.monotonic()
    shot = None
    while time.monotonic() - started < HOLD:
        lines += probe.lines()
        if shot is None and time.monotonic() - started > HOLD / 2:
            shot = shoot(hwnd)
        time.sleep(0.01)
    send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP))
    held, lost = peaks(lines)
    if len(held) < 10:
        return f"3: only {len(held)} callbacks while z was held"
    gaps = [b[0] - a[0] for a, b in zip(held, held[1:])]
    usual = statistics.median(gaps)
    quietest = min(p for _, p in held)
    print(
        f"3: {len(held)} callbacks in {HOLD} s, interval {usual / 1000:.1f} ms, "
        f"longest {max(gaps) / 1000:.1f} ms, quietest peak {quietest:.3f}, shot {shot}"
    )
    if lost:
        return "3: the probe lost records"
    if max(gaps) > GAP * usual:
        return f"3: a callback came {max(gaps) / 1000:.1f} ms after the one before"
    if quietest < QUIET:
        return f"3: the sound dropped to {quietest} while z was held"
    return None


def main():
    sys.stdout.reconfigure(line_buffering=True)
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE)], env=env)
    probe = Probe(PROBE)
    try:
        hwnd = wait_window(process)
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        deadline = time.monotonic() + READY_TIMEOUT
        while probe.pad is None and time.monotonic() < deadline:
            probe.lines()
            time.sleep(0.05)
        if not bring_to_front(hwnd):
            print("FAIL: the keyboard window did not come to the front")
            return 1
        error = open_panes(probe) or play(probe, hwnd)
        if error:
            print(f"FAIL: {error}")
            return 1
        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        try:
            code = process.wait(timeout=EXIT_TIMEOUT)
        except subprocess.TimeoutExpired:
            print(f"FAIL: still running {EXIT_TIMEOUT:.0f} s after WM_CLOSE")
            return 1
        if code != 0:
            print(f"FAIL: exit code {code}")
            return 1
        print("PASS")
        return 0
    finally:
        probe.close()
        if process.poll() is None:
            process.kill()
            process.wait()


if __name__ == "__main__":
    sys.exit(main())
