"""Play the `z` pad with a real key press and a real mouse press, and check the output.

PASS: for each press, a probe peak > 0.01 shows up within 300 ms of the press, and a peak
< 0.001 within 2 s of the release. Times are measured here, from sending the input to seeing
the peak line in the probe file, so they include the app's 20 ms probe interval.
The key goes in by scancode (SendInput), so it reaches the app as the physical `z` key; the
mouse goes to the `z` pad's center, which the app writes to the probe file as `pad <x> <y>`.
The exe runs with LOCALAPPDATA under target/e2e, which is kept between runs (see
e2e_launch.py). No key goes in before the app writes `settled` to the probe file: until then
it opens instruments on the UI thread, which holds keys back for longer than 300 ms.
With --companions, the settings and piano panes are opened by their keys first and the pads
are checked with them open (see e2e_companions.py). With --expression, velocity, modulation and
help are checked by their keys first (see e2e_expression.py). With --containers, a Drum container
is created and played by its keys first (see e2e_containers.py). With --resident, Ctrl+T shows
the cat-plugin-player browser after the pads were checked, and the player ends with the keyboard
(see e2e_resident.py). With --history, phrases and a Loop take are played first, and after the
app has closed today's history file holds them (see e2e_phrases.py). With --loop, a phrase loop
of `z` replays every measure, is kept with Ctrl+Enter and stopped with Ctrl+E first, and after the
app has closed it is in the history and pinned (see e2e_loop.py). With --random, F2 plays a
random patch and a Drum container plays its catalog rows first (see e2e_random.py). With --kit,
a Drum Kit container is created from the player's default kit and played after the pads were
checked, and Ctrl+T shows the player's kit browser (see e2e_kit.py).
A new keyboard opens in the Simple view, which plays the pads alone; with any of these options
the Full view is chosen from the command palette first (see e2e_view.py).
"""

import argparse
import ctypes
import ctypes.wintypes as wintypes
import os
import subprocess
import sys
import time

import e2e_companions
import e2e_containers
import e2e_expression
import e2e_kit
import e2e_loop
import e2e_phrases
import e2e_random
import e2e_resident
from e2e_launch import (
    EXE,
    EXIT_TIMEOUT,
    ROOT,
    TITLE,
    WM_CLOSE,
    forget_workspace,
    unreached,
    user32,
    wait_window,
)

LOCAL = ROOT / "target" / "e2e" / "keys" / "local"
PROBE = ROOT / "target" / "e2e" / "keys" / "probe.txt"
# The patch catalog, then every instrument: about 12 s.
SETTLED_TIMEOUT = 60.0
HOLD = 0.5
SOUND_WITHIN = 0.3
SILENT_WITHIN = 2.0
LOUD = 0.01
QUIET = 0.001
SCAN_Z = 0x2C

KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_SCANCODE = 0x0008
MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
INPUT_MOUSE = 0
INPUT_KEYBOARD = 1
VK_MENU = 0x12


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", wintypes.LONG),
        ("dy", wintypes.LONG),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [
        ("uMsg", wintypes.DWORD),
        ("wParamL", wintypes.WORD),
        ("wParamH", wintypes.WORD),
    ]


class INPUTUNION(ctypes.Union):
    _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT), ("hi", HARDWAREINPUT)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("u", INPUTUNION)]


def send(*inputs):
    array = (INPUT * len(inputs))(*inputs)
    sent = user32.SendInput(len(inputs), array, ctypes.sizeof(INPUT))
    if sent != len(inputs):
        raise OSError(f"SendInput sent {sent} of {len(inputs)}: {ctypes.get_last_error()}")


def key_input(vk=0, scan=0, flags=0):
    return INPUT(type=INPUT_KEYBOARD, u=INPUTUNION(ki=KEYBDINPUT(vk, scan, flags, 0, 0)))


def mouse_input(flags):
    return INPUT(type=INPUT_MOUSE, u=INPUTUNION(mi=MOUSEINPUT(0, 0, 0, flags, 0, 0)))


class Probe:
    """Reads the probe file as the app appends to it, noting when each line was seen."""

    def __init__(self, path):
        self.path = path
        self.file = None
        self.rest = ""
        self.pad = None
        # (time seen, lane, word) of every `word` line so far.
        self.words = []
        # `settled` lines so far: one each time no instrument was left to open.
        self.settled = 0

    def lines(self):
        """New complete lines, each with the time it was read."""
        if self.file is None:
            if not self.path.is_file():
                return []
            self.file = open(self.path, encoding="utf-8")
        text = self.rest + self.file.read()
        *complete, self.rest = text.split("\n")
        now = time.monotonic()
        found = []
        for line in complete:
            if line.startswith("pad "):
                _, x, y = line.split()
                self.pad = (float(x), float(y))
            elif line.startswith("word "):
                _, _, lane, word = line.split()
                self.words.append((now, int(lane), int(word, 16)))
            elif line == "settled":
                self.settled += 1
            found.append((now, line))
        return found

    def wait_settled(self, after=0):
        """Waits until the app has settled more than `after` times; returns an error or None."""
        deadline = time.monotonic() + SETTLED_TIMEOUT
        while True:
            self.lines()
            if self.settled > after:
                return None
            if time.monotonic() > deadline:
                return f"the app still opens instruments after {SETTLED_TIMEOUT:.0f} s"
            time.sleep(0.02)

    def wait_peak(self, test, timeout):
        """Seconds from now until a peak line passes `test`, or None after `timeout`."""
        start = time.monotonic()
        while True:
            for seen, line in self.lines():
                if seen - start > timeout:
                    return None
                if line.startswith("peak ") and test(float(line.split()[2])):
                    return seen - start
            if time.monotonic() - start > timeout:
                return None
            time.sleep(0.002)

    def close(self):
        if self.file is not None:
            self.file.close()


def wait_settled(path):
    """`Probe.wait_settled` on the probe file `path`, for a script that reads nothing else of
    it."""
    probe = Probe(path)
    try:
        return probe.wait_settled()
    finally:
        probe.close()


def bring_to_front(hwnd):
    """SetForegroundWindow is refused to a background process unless it just had input."""
    for _ in range(5):
        user32.ShowWindow(hwnd, 9)  # SW_RESTORE
        user32.SetForegroundWindow(hwnd)
        if user32.GetForegroundWindow() == hwnd:
            return True
        send(key_input(vk=VK_MENU), key_input(vk=VK_MENU, flags=KEYEVENTF_KEYUP))
        time.sleep(0.2)
    return user32.GetForegroundWindow() == hwnd


def check(name, probe, press, release):
    """Presses, holds, releases; returns an error message or None."""
    if probe.wait_peak(lambda p: p < QUIET, SILENT_WITHIN) is None:
        return f"{name}: not silent before the press"
    press()
    started = time.monotonic()
    sound = probe.wait_peak(lambda p: p > LOUD, SOUND_WITHIN)
    time.sleep(max(0.0, HOLD - (time.monotonic() - started)))
    release()
    silent = probe.wait_peak(lambda p: p < QUIET, SILENT_WITHIN)
    shown = lambda t: "none" if t is None else f"{t * 1000:.0f} ms"
    print(f"{name}: peak > {LOUD} after {shown(sound)}, peak < {QUIET} after {shown(silent)}")
    if sound is None:
        return f"{name}: no peak > {LOUD} within {SOUND_WITHIN * 1000:.0f} ms of the press"
    if silent is None:
        return f"{name}: no peak < {QUIET} within {SILENT_WITHIN:.0f} s of the release"
    return None


def full_view():
    """Ctrl+Shift+P, `full`, Enter: the Full view, which reaches takes, Loops and containers."""
    import e2e_palette

    e2e_palette.run("full")
    time.sleep(0.3)


def play(hwnd, probe, pid, full, companions, expression, containers, history, loop, random):
    """Returns an error message or None; the resident step runs after this."""
    if not bring_to_front(hwnd):
        return "the keyboard window did not come to the front"
    time.sleep(0.2)
    if full:
        full_view()
    keys = (send, key_input, KEYEVENTF_SCANCODE, KEYEVENTF_KEYUP)
    if random:
        error = e2e_random.check(LOCAL, probe, *keys)
        if error:
            return error
    if history:
        error = e2e_phrases.check(probe, *keys)
        if error:
            return error
    if loop:
        error = e2e_loop.check(probe, *keys)
        if error:
            return error
    if companions:
        error = e2e_companions.check(LOCAL, pid, hwnd, *keys)
        if error:
            return error
    if expression:
        error = e2e_expression.check(pid, hwnd, probe, SCAN_Z, *keys)
        if error:
            return error
    if containers:
        played = lambda name, press, release: check(name, probe, press, release)
        error = e2e_containers.check(hwnd, probe, SCAN_Z, played, *keys)
        if error:
            return error
    error = check(
        "key z",
        probe,
        lambda: send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE)),
        lambda: send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP)),
    )
    if error:
        return error
    probe.lines()
    if probe.pad is None:
        return "no pad line in the probe file"
    point = wintypes.POINT(round(probe.pad[0]), round(probe.pad[1]))
    user32.ClientToScreen(hwnd, ctypes.byref(point))
    user32.SetCursorPos(point.x, point.y)
    time.sleep(0.1)
    error = check(
        "mouse on z",
        probe,
        lambda: send(mouse_input(MOUSEEVENTF_LEFTDOWN)),
        lambda: send(mouse_input(MOUSEEVENTF_LEFTUP)),
    )
    if error or not companions:
        return error
    return e2e_companions.settings_keys(LOCAL, probe, SCAN_Z, *keys)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--companions", action="store_true")
    parser.add_argument("--expression", action="store_true")
    parser.add_argument("--containers", action="store_true")
    parser.add_argument("--resident", action="store_true")
    parser.add_argument("--history", action="store_true")
    parser.add_argument("--loop", action="store_true")
    parser.add_argument("--random", action="store_true")
    parser.add_argument("--kit", action="store_true")
    args = parser.parse_args()
    # The player's patch names may hold characters a cp932 console cannot show.
    sys.stdout.reconfigure(errors="backslashreplace")
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    # Physical pixels, as the app writes the pad position.
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    e2e_phrases.day_file(LOCAL).unlink(missing_ok=True)
    e2e_loop.pins_file(LOCAL).unlink(missing_ok=True)
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    if args.resident:
        # The player inherits it and writes its resident log there.
        e2e_resident.TEMP.mkdir(parents=True, exist_ok=True)
        e2e_resident.LOG.unlink(missing_ok=True)
        env.update(TEMP=str(e2e_resident.TEMP), TMP=str(e2e_resident.TEMP))
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    probe = Probe(PROBE)
    player = None
    try:
        hwnd = wait_window(process)
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        error = unreached(LOCAL) or probe.wait_settled() or play(
            hwnd,
            probe,
            process.pid,
            any(vars(args).values()),
            args.companions,
            args.expression,
            args.containers,
            args.history,
            args.loop,
            args.random,
        )
        if not error and args.kit:
            keys = (send, key_input, KEYEVENTF_SCANCODE, KEYEVENTF_KEYUP)
            error, player = e2e_kit.check(LOCAL, probe, process.pid, *keys)
        if not error and args.resident:
            keys = (send, key_input, KEYEVENTF_SCANCODE, KEYEVENTF_KEYUP)
            error, player = e2e_resident.check(process.pid, hwnd, bring_to_front, *keys)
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
        if player is not None:
            error = e2e_resident.wait_gone(player)
            player = None
            if error:
                print(f"FAIL: {error}")
                return 1
        if args.history:
            error = e2e_phrases.verify(LOCAL)
            if error:
                print(f"FAIL: {error}")
                return 1
        if args.loop:
            error = e2e_loop.verify(LOCAL)
            if error:
                print(f"FAIL: {error}")
                return 1
        print("PASS")
        return 0
    finally:
        probe.close()
        if process.poll() is None:
            process.kill()
            process.wait()
        if player is not None:
            e2e_resident.wait_gone(player)


if __name__ == "__main__":
    sys.exit(main())
