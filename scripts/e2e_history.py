"""Open the history window over two days of files, pin and reorder, and find the pins again.

Before the runs, two day files (2026-12-08 and 2026-12-09, two phrases each of one pitch) are
written under the scratch LOCALAPPDATA, and the pins file is removed.
Run 1: Ctrl+J adds the history pane to the keyboard window's layout and the keys go to it
(the keyboard window stays the foreground window and no other window opens). P pins the newest row (12-09 #2), Down and P pin 12-09 #1 after it, Ctrl+Up moves that
one above, Esc closes the pane. After the app has closed, the pins file holds 12-09 #1 then
12-09 #2.
Run 2: Ctrl+J opens the pane again; Enter makes its first row the Loop, so the Note On of
12-09 #1 repeats on the keyboard's lane and is heard; Down and Space audition the next row, the
Note On of 12-09 #2. So the pins were listed first and in their order. The pins file is the same
after the app has closed. A screenshot of the keyboard window is kept in target/e2e/history.
"""

import ctypes
import datetime
import json
import os
import subprocess
import sys
import time

import e2e_companions
from e2e_companions import KEYEVENTF_EXTENDEDKEY, VK_CONTROL
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    READY_TIMEOUT,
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
    windows,
)

BASE = ROOT / "target" / "e2e" / "history"
LOCAL = BASE / "local"
PROBE = BASE / "probe.txt"
SCAN_J, SCAN_P, SCAN_UP, SCAN_DOWN = 0x24, 0x19, 0x48, 0x50
SCAN_ENTER, SCAN_SPACE, SCAN_ESCAPE = 0x1C, 0x39, 0x01
NOTE_ON = 0x20900000
# Pitches of each day's #1 and #2.
DAYS = {"2026-12-08": [60, 62], "2026-12-09": [64, 65]}
EXPECTED = [{"date": "2026-12-09", "number": 1}, {"date": "2026-12-09", "number": 2}]
HEARD_WITHIN = 3.0
LOUD = 0.01


def data_dir():
    return LOCAL / "audio-plugin-keyboard"


def vlq(value):
    out = [value & 0x7F]
    value >>= 7
    while value:
        out.append(0x80 | (value & 0x7F))
        value >>= 7
    return bytes(reversed(out))


def track(number, container, pitch):
    """One phrase of a quarter note at 120 BPM, as the app writes an entry."""
    events = [
        (0, b"\xff\x03" + vlq(len(name := f"#{number} Phrase".encode())) + name),
        (0, b"\xff\x04" + vlq(len(c := container.encode())) + c),
        (0, b"\xff\x51\x03\x07\xa1\x20"),
        (0, bytes([0x90, pitch, 100])),
        (480, bytes([0x80, pitch, 0])),
        (480, b"\xff\x2f\x00"),
    ]
    body, last = b"", 0
    for tick, event in events:
        body += vlq(tick - last) + event
        last = tick
    return b"MTrk" + len(body).to_bytes(4, "big") + body


def write_days():
    history = data_dir() / "history"
    history.mkdir(parents=True, exist_ok=True)
    for date, pitches in DAYS.items():
        tracks = [track(n, "Init Saw", p) for n, p in enumerate(pitches, 1)]
        header = b"MThd\0\0\0\x06\0\x01" + len(tracks).to_bytes(2, "big") + (480).to_bytes(2, "big")
        (history / f"{date}.mid").write_bytes(header + b"".join(tracks))
    (history / "pins.json").unlink(missing_ok=True)
    # Nothing played today goes above the two days.
    (history / f"{datetime.date.today():%Y-%m-%d}.mid").unlink(missing_ok=True)


def read_pins():
    return json.loads((data_dir() / "history" / "pins.json").read_text(encoding="utf-8"))


def tap(scan, modifiers=(), flags=0):
    down = [key_input(vk=vk) for vk in modifiers]
    up = [key_input(vk=vk, flags=KEYEVENTF_KEYUP) for vk in reversed(modifiers)]
    send(
        *down,
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | flags),
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | flags | KEYEVENTF_KEYUP),
        *up,
    )
    time.sleep(0.15)


def arrow(scan, modifiers=()):
    tap(scan, modifiers, KEYEVENTF_EXTENDEDKEY)


def open_history(pid, keyboard):
    """Ctrl+J; returns an error or None."""
    if "history" in root_views(read_layout(LOCAL)):
        return "the history pane is open before Ctrl+J"
    before = set(windows(pid))
    tap(SCAN_J, (VK_CONTROL,))
    if not wait_for(lambda: "history" in root_views(read_layout(LOCAL))):
        return "Ctrl+J did not add the history pane"
    if user32.GetForegroundWindow() != keyboard:
        return "the keyboard window is not the foreground window"
    others = [t for _, t in set(windows(pid)) - before]
    if others:
        return f"other OS windows opened: {others}"
    print("Ctrl+J: the history pane is in the keyboard window")
    return None


def heard(probe, pitch, after):
    """Waits for a Note On of `pitch` seen after `after` and a loud peak; returns an error."""
    deadline = time.monotonic() + HEARD_WITHIN
    while time.monotonic() < deadline:
        probe.lines()
        ons = [
            (seen, lane)
            for seen, lane, w in probe.words
            if seen > after and w & 0xFFF00000 == NOTE_ON and w >> 8 & 0x7F == pitch and w & 0x7F
        ]
        if ons:
            loud = probe.wait_peak(lambda p: p > LOUD, 1.0)
            if loud is None:
                return f"the Note On of {pitch} was not heard"
            print(f"Note On {pitch} on lane {ons[0][1]} after {ons[0][0] - after:.2f} s, heard")
            return None
        time.sleep(0.02)
    played = [(lane, w >> 8 & 0x7F) for seen, lane, w in probe.words if seen > after]
    return f"no Note On of {pitch} within {HEARD_WITHIN} s; words after: {played}"


def first_run(pid, keyboard, probe):
    error = open_history(pid, keyboard)
    if error:
        return error
    tap(SCAN_P)
    arrow(SCAN_DOWN)
    tap(SCAN_P)
    arrow(SCAN_UP, (VK_CONTROL,))
    time.sleep(0.3)
    BASE.mkdir(parents=True, exist_ok=True)
    e2e_companions.SHOTS = BASE
    print(f"screenshot: {e2e_companions.shoot(keyboard, 'history')}")
    tap(SCAN_ESCAPE)
    if not wait_for(lambda: "history" not in root_views(read_layout(LOCAL))):
        return "Esc did not close the history pane"
    return None


def second_run(pid, keyboard, probe):
    error = open_history(pid, keyboard)
    if error:
        return error
    after = time.monotonic()
    tap(SCAN_ENTER)
    error = heard(probe, DAYS["2026-12-09"][0], after)
    if error:
        return f"Enter: {error}"
    arrow(SCAN_DOWN)
    after = time.monotonic()
    tap(SCAN_SPACE)
    error = heard(probe, DAYS["2026-12-09"][1], after)
    return f"Down, Space: {error}" if error else None


def run(step):
    """Launches the app, runs `step(pid, keyboard, probe)`, closes it; returns an error or None."""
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
        error = step(process.pid, hwnd, probe)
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
    sys.stdout.reconfigure(errors="backslashreplace")
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    write_days()
    for name, step in [("run 1", first_run), ("run 2", second_run)]:
        error = run(step)
        if error:
            print(f"FAIL: {name}: {error}")
            return 1
        pins = read_pins()
        print(f"{name}: pins.json {pins}")
        if pins != EXPECTED:
            print(f"FAIL: {name}: the pins are not {EXPECTED}")
            return 1
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
