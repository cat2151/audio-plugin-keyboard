"""Put effects on a patch by real keys, from choosing them to starting the app again.

The way through, in the Simple view of a new keyboard:
1. Ctrl+T, `init sine` chooses a steady dry patch in cat-plugin-player's browser.
2. Ctrl+X `a`, `cathedral 1` adds a reverb (Surge XT Effects). Its browser gives the keys back to
   the row: `z` sends no Note On until Esc.
3. Ctrl+X `a`, `overdrive` adds a second effect of the same plugin.
4. Ctrl+X `b` switches the second one off, Ctrl+X Delete removes it.
5. Ctrl+X `a`, `crunchy` adds another one, `b` switches it off, and the app is closed and started.
6. F6, Ctrl+F6 folds the pane of the effects, `z` still sounds, and Ctrl+X unfolds it.

`z` is played between the steps. Its sound is its level while held and how long it rings after
the Note Off, both by the times and peaks of the audio callback. PASS: the sound changes with
each effect added, is the one before the second effect again after `b`, after Delete, and after
the restart; workspace.mid holds the effects in their order with their bypass each time.
A screenshot of the window with two effects, one switched off, goes to
target/e2e/effects/row.png, with the plugins' images copied from the author's cache.

The exe runs with LOCALAPPDATA under target/e2e/effects (see e2e_launch.py); the player runs on
its real data (see e2e_resident.py).
"""

import ctypes
import json
import os
import shutil
import statistics
import subprocess
import sys
import time

from e2e_companions import KEYEVENTF_EXTENDEDKEY, SCAN_F6, VK_CONTROL, rect
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    LOUD,
    QUIET,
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
    find,
    folded,
    forget_workspace,
    read_layout,
    unreached,
    user32,
    wait_for,
    wait_window,
)
from e2e_resident import PLAYER, children, wait_gone

BASE = ROOT / "target" / "e2e" / "effects"
LOCAL = BASE / "local"
PROBE = BASE / "probe.txt"
TEMP = BASE / "temp"
LOG = TEMP / "cat-resident-log" / "player.log"
CHAIN = b"\x7dcat-plugin-player\0chain\0"
NOTE_ON = 0x2090
NOTE_OFF = 0x2080
# A first start of the player may scan the installed plugins and read its catalog.
SHOW = 60.0
ANSWER = 60.0
SAVED_WITHIN = 4.0
HOLD = 1.0
RING = 8.0
# Two plays of one chain differ by less than these.
SAME_LEVEL = 0.15
SAME_TAIL = 0.3
SCANS = dict(zip("qwertyuiop", range(0x10, 0x1A)))
SCANS.update(zip("asdfghjkl", range(0x1E, 0x27)))
SCANS.update(zip("zxcvbnm", range(0x2C, 0x33)))
SCANS.update({" ": 0x39, "1": 0x02, "/": 0x35})
SCAN_ENTER = 0x1C
SCAN_ESCAPE = 0x01
SCAN_DELETE = 0x53


def tap(hwnd, scan, ctrl=False, flags=0):
    """A key for `hwnd` only: it goes to whichever window is in front."""
    if user32.GetForegroundWindow() != hwnd and not bring_to_front(hwnd):
        raise RuntimeError("the window the key is for did not come to the front")
    down = [key_input(vk=VK_CONTROL)] if ctrl else []
    up = [key_input(vk=VK_CONTROL, flags=KEYEVENTF_KEYUP)] if ctrl else []
    flags |= KEYEVENTF_SCANCODE
    send(
        *down,
        key_input(scan=scan, flags=flags),
        key_input(scan=scan, flags=flags | KEYEVENTF_KEYUP),
        *up,
    )
    time.sleep(0.05)


def effects():
    """(preset name, bypass) of the one container's effects in workspace.mid, or None."""
    try:
        data = (LOCAL / "audio-plugin-keyboard" / "workspace.mid").read_bytes()
        at = data.index(CHAIN) + len(CHAIN)
        # Text of one byte per character keeps the offsets; the names are ASCII.
        chain, _ = json.JSONDecoder().raw_decode(data[at:].decode("latin-1"))
    except (OSError, ValueError):
        return None
    return [(e["preset_name"], e.get("bypass", False)) for e in chain["effects"]]


def saved(want):
    """An error unless workspace.mid comes to hold `want`: (part of the name, bypass) each."""
    held = lambda: (got := effects()) is not None and len(got) == len(want) and all(
        name.lower().find(part) >= 0 and off == bypass
        for (name, off), (part, bypass) in zip(got, want)
    )
    return None if wait_for(held, SAVED_WITHIN) else f"workspace.mid holds {effects()}, not {want}"


class App:
    def __init__(self):
        PROBE.unlink(missing_ok=True)
        env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
        # The player inherits it and writes its resident log there.
        env.update(TEMP=str(TEMP), TMP=str(TEMP))
        self.process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
        self.probe = Probe(PROBE)
        self.player = None
        self.hwnd = None

    def ready(self):
        self.hwnd = wait_window(self.process)
        if self.hwnd is None:
            raise RuntimeError(f"no '{TITLE}' window (exit code {self.process.poll()})")
        error = self.probe.wait_settled()
        if error:
            raise RuntimeError(error)
        if not bring_to_front(self.hwnd):
            raise RuntimeError("the keyboard window did not come to the front")
        time.sleep(0.2)

    def key(self, letter):
        tap(self.hwnd, SCANS[letter])

    def row(self):
        """Ctrl+X: the keys go to the row of effects."""
        tap(self.hwnd, SCANS["x"], ctrl=True)

    def escape(self):
        tap(self.hwnd, SCAN_ESCAPE)

    def choose(self, title, query, preset):
        """Finds `query` in the browser `title` asked for, waits until the keyboard plays
        `preset`, and closes the browser."""
        if not wait_for(lambda: children(self.process.pid, PLAYER.name), 10.0):
            raise RuntimeError("no cat-plugin-player was started")
        self.player = children(self.process.pid, PLAYER.name)[0]
        if not wait_for(lambda: find(self.player, title), SHOW):
            raise RuntimeError(f"no '{title}' window within {SHOW:.0f} s")
        hwnd = find(self.player, title)
        ready = lambda: "effect_open=true" in log() or "patch_open=true" in log()
        wait_for(ready, 5.0)
        time.sleep(1.0)
        # Before the catalog is read, the browser has no search field to take the text.
        deadline = time.monotonic() + ANSWER
        before = len(log())
        answers = lambda: [
            line for line in log()[before:].splitlines()
            if " answer for " in line and preset in line.lower()
        ]
        while not answers():
            if time.monotonic() > deadline:
                raise RuntimeError(f"'{query}' got no answer for '{preset}' (see {LOG})")
            tap(hwnd, SCANS["/"])
            time.sleep(0.2)
            tap(hwnd, SCANS["a"], ctrl=True)
            for letter in query:
                tap(hwnd, SCANS[letter])
            tap(hwnd, SCAN_ENTER)
            wait_for(answers, 10.0)
        print(f"  {answers()[-1].split(' ', 2)[2]}")
        if not answers()[-1].endswith(": Ok(())"):
            raise RuntimeError("the keyboard did not play it")
        tap(hwnd, SCAN_ESCAPE)
        if not wait_for(lambda: user32.GetForegroundWindow() == self.hwnd):
            raise RuntimeError("the keyboard did not get the focus back from the browser")
        time.sleep(0.3)

    def notes(self, seconds):
        """Note On words the app sends in `seconds`."""
        self.probe.lines()
        seen = len(self.probe.words)
        time.sleep(seconds)
        self.probe.lines()
        return [w for _, _, w in self.probe.words[seen:] if w >> 16 == NOTE_ON and w & 0x7F]

    def play(self, name):
        """(level while held, seconds it rings after the Note Off) of `z`."""
        if self.probe.wait_peak(lambda p: p < QUIET, RING) is None:
            raise RuntimeError(f"{name}: not silent before z")
        time.sleep(0.3)
        self.probe.lines()
        if user32.GetForegroundWindow() != self.hwnd and not bring_to_front(self.hwnd):
            raise RuntimeError("the keyboard window did not come to the front")
        send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE))
        time.sleep(HOLD)
        send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP))
        time.sleep(0.3)
        on = off = None
        peaks = []
        deadline = time.monotonic() + RING
        while time.monotonic() < deadline:
            for _, line in self.probe.lines():
                kind, *rest = line.split()
                if kind == "peak":
                    peaks.append((int(rest[0]), float(rest[1])))
                elif kind == "word" and int(rest[2], 16) >> 16 == NOTE_ON and on is None:
                    on = int(rest[0])
                elif kind == "word" and int(rest[2], 16) >> 16 == NOTE_OFF:
                    off = int(rest[0])
            if off and peaks and all(p < QUIET for at, p in peaks if at > peaks[-1][0] - 300_000):
                break
            time.sleep(0.05)
        if on is None or off is None:
            raise RuntimeError(f"{name}: z sent Note On at {on} and Note Off at {off}")
        level = statistics.median(p for at, p in peaks if (on + off) / 2 < at < off)
        rung = max((at for at, p in peaks if at > off and p > QUIET), default=off)
        sound = (level, (rung - off) / 1e6)
        print(f"{name}: level {sound[0]:.3f}, rings {sound[1]:.2f} s")
        if level < LOUD:
            raise RuntimeError(f"{name}: z is not heard")
        return sound

    def close(self):
        user32.PostMessageW(self.hwnd, WM_CLOSE, 0, 0)
        code = self.process.wait(timeout=EXIT_TIMEOUT)
        if code != 0:
            raise RuntimeError(f"exit code {code}")
        player, self.player = self.player, None
        error = player and wait_gone(player)
        if error:
            raise RuntimeError(error)

    def end(self):
        self.probe.close()
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()
        if self.player is not None:
            wait_gone(self.player)


def log():
    try:
        return LOG.read_text(encoding="utf-8", errors="replace")
    except FileNotFoundError:
        return ""


def alike(a, b):
    return abs(a[0] - b[0]) <= SAME_LEVEL * max(a[0], b[0]) and abs(a[1] - b[1]) <= SAME_TAIL


def expect(condition, message):
    if not condition:
        raise RuntimeError(message)


def expect_saved(want):
    error = saved(want)
    expect(not error, error)
    print(f"  saved: {effects()}")


def first_run(app):
    tap(app.hwnd, SCANS["t"], ctrl=True)
    app.choose("Browse patches", "init sine", "init sine")
    dry = app.play("dry")
    app.row()
    app.key("a")
    app.choose("Browse effects", "cathedral 1", "cathedral 1")
    app.key("z")
    expect(not app.notes(0.3), "z sounded while the row of effects had the keys")
    app.escape()
    one = app.play("reverb")
    expect(not alike(dry, one), "the first effect did not change the sound")
    expect_saved([("cathedral 1", False)])
    app.row()
    app.key("a")
    app.choose("Browse effects", "overdrive", "overdrive")
    app.escape()
    two = app.play("reverb, overdrive")
    expect(not alike(one, two), "the second effect did not change the sound")
    expect_saved([("cathedral 1", False), ("overdrive", False)])
    app.row()
    app.key("b")
    app.escape()
    expect(alike(one, app.play("overdrive off")), "b did not bring back the sound before it")
    expect_saved([("cathedral 1", False), ("overdrive", True)])
    app.row()
    tap(app.hwnd, SCAN_DELETE, flags=KEYEVENTF_EXTENDEDKEY)
    app.escape()
    expect(alike(one, app.play("overdrive removed")), "Delete changed the sound")
    expect_saved([("cathedral 1", False)])
    app.row()
    app.key("a")
    app.choose("Browse effects", "crunchy", "crunchy")
    app.key("b")
    expect_saved([("cathedral 1", False), ("crunchy", True)])
    shoot(app.hwnd)
    app.escape()
    app.close()
    return one


def shoot(hwnd):
    try:
        from PIL import ImageGrab
    except ImportError:
        print("  screenshot: skipped (PIL is not installed)")
        return
    path = BASE / "row.png"
    ImageGrab.grab(bbox=rect(hwnd), all_screens=True).save(path)
    print(f"  screenshot: {path}")


def second_run(app, one):
    expect(alike(one, app.play("started again")), "the sound changed over the restart")
    tap(app.hwnd, SCAN_F6)
    time.sleep(0.2)
    tap(app.hwnd, SCAN_F6, ctrl=True)
    is_folded = lambda: folded(read_layout(LOCAL), "chain")
    expect(wait_for(is_folded, SAVED_WITHIN), "F6, Ctrl+F6 did not fold the pane of the effects")
    expect(alike(one, app.play("folded")), "the sound changed with the pane folded")
    app.row()
    expect(wait_for(lambda: not is_folded(), SAVED_WITHIN), "Ctrl+X did not unfold the pane")
    # The autosave rewrites the file from what the app resumed.
    app.key("b")
    expect_saved([("cathedral 1", False), ("crunchy", False)])
    app.key("b")
    expect_saved([("cathedral 1", False), ("crunchy", True)])
    app.escape()
    app.close()


def copy_images():
    """The plugins' images, which the app looks for under LOCALAPPDATA."""
    real = os.path.join(os.environ["LOCALAPPDATA"], "cat-plugin-player")
    copy = LOCAL / "cat-plugin-player"
    if os.path.isdir(os.path.join(real, "plugin-icons")):
        shutil.copytree(
            os.path.join(real, "plugin-icons"), copy / "plugin-icons", dirs_exist_ok=True
        )
        shutil.copy2(os.path.join(real, "plugin-list-cache.json"), copy)


def main():
    # The player's patch names may hold characters a cp932 console cannot show.
    sys.stdout.reconfigure(errors="backslashreplace", line_buffering=True)
    for exe in (EXE, PLAYER):
        if not exe.is_file():
            print(f"FAIL: {exe} is missing; run cargo build --release in its repo")
            return 1
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    TEMP.mkdir(parents=True, exist_ok=True)
    LOG.unlink(missing_ok=True)
    forget_workspace(LOCAL)
    copy_images()
    app = None
    try:
        app = App()
        app.ready()
        error = unreached(LOCAL)
        expect(not error, error)
        one = first_run(app)
        app.end()
        app = App()
        app.ready()
        second_run(app, one)
    except (RuntimeError, subprocess.TimeoutExpired) as error:
        print(f"FAIL: {error}")
        return 1
    finally:
        if app is not None:
            app.end()
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
