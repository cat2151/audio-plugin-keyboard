"""Play the Simple view's arpeggio by real keys through random patches, held and not, and stop it.

The exe runs with LOCALAPPDATA under target/e2e/arpeggio (kept between runs, see e2e_launch.py)
as a new keyboard, and the keys go in once the app has settled (see e2e_keys.py).
Steps: Tab (Triad), Ctrl+A opens the pane, `z` is held, Space plays another patch, `z` is
released; a click on `hold` (its place is the probe's `hold <x> <y>`) turns it on; `z` is tapped,
Space plays another patch, `x` is tapped, Esc stops it, Ctrl+A closes the pane.
PASS when the probe holds three arpeggios (`judge`): the triad of `z` over two octaves while it was
held, the same going on after the tap, and the triad of `x` taking its place without a rest;
within each, every note is the next of the lap, 125 ms after the one before; both patches sound;
one note sounds at a time and none is left; and nothing plays after Esc. Today's history file
then holds the notes of the first, and one lap of each of the others.
`src/main/arpeggio_native_tests.rs` goes the same way without a window.
"""

import ctypes
import ctypes.wintypes as wintypes
import json
import os
import subprocess
import sys
import time

import e2e_companions
import e2e_palette
from e2e_companions import VK_CONTROL
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP,
    SCAN_Z,
    Probe,
    bring_to_front,
    key_input,
    mouse_input,
    send,
)
from e2e_launch import (
    EXE,
    ROOT,
    TITLE,
    forget_workspace,
    read_layout,
    root_views,
    unreached,
    user32,
    wait_for,
    wait_window,
)
from e2e_phrases import day_file, tracks
from e2e_random import PATCH_TIMEOUT, wait_random

BASE = ROOT / "target" / "e2e" / "arpeggio"
LOCAL = BASE / "local"
PROBE = BASE / "probe.txt"
SCAN_TAB, SCAN_A, SCAN_X, SCAN_SPACE, SCAN_ESCAPE = 0x0F, 0x1E, 0x2D, 0x39, 0x01
LAP_Z = [48, 52, 55, 60, 64, 67]
LAP_X = [50, 53, 57, 62, 65, 69]
RUNS = [LAP_Z, LAP_Z, LAP_X]
STEP_MS = 125.0
# The probe's times are the callbacks' own, which jitter; a callback is about 10 ms.
JITTER_MS = 20.0
# A longer time between two notes is a stop.
STOPPED_MS = 500.0
# Notes on each side of a change of patch.
AROUND = 4
SOUNDS = 0.001


def read_probe(path):
    """The Note Ons as {ms, pitch, runs on from the one before}, grouped into arpeggios, with the
    index of the first note after each `random` line, the peaks, and an error or None."""
    runs, sounding, peaks = [], set(), []
    changed = False
    for line in path.read_text(encoding="utf-8").splitlines():
        kind, *rest = line.split()
        if kind == "random":
            changed = True
        elif kind == "peak":
            peaks.append((int(rest[0]) / 1000, float(rest[1])))
        elif kind == "lost":
            return runs, peaks, f"the probe lost {rest[0]} records"
        elif kind == "word":
            ms, word = int(rest[0]) / 1000, int(rest[2], 16)
            pitch = (word >> 8) & 0x7F
            if word >> 16 == 0x2080:
                sounding.discard(pitch)
            elif word >> 16 == 0x2090:
                if sounding:
                    return runs, peaks, f"{pitch} began at {ms:.0f} ms while {sounding} sounded"
                sounding.add(pitch)
                last = runs[-1] if runs else None
                rested = last is None or ms - last["notes"][-1][0] > STOPPED_MS
                if rested or (pitch in LAP_X) != (last["notes"][-1][1] in LAP_X):
                    runs.append({"notes": [], "changes": [], "rested": rested})
                if changed:
                    runs[-1]["changes"].append((len(runs[-1]["notes"]), ms))
                    changed = False
                runs[-1]["notes"].append((ms, pitch))
    return runs, peaks, f"{sounding} still sound at the end" if sounding else None


def judge(runs, peaks, error):
    """Returns an error message or None."""
    if error:
        return error
    if len(runs) != len(RUNS):
        return f"{len(runs)} arpeggios, not {len(RUNS)}: {runs}"
    before = None
    for n, (run, lap) in enumerate(zip(runs, RUNS), 1):
        notes = run["notes"]
        if run["rested"] != (n < 3):
            return f"arpeggio {n}: a rest before it: {run['rested']}"
        played = [pitch for _, pitch in notes]
        if played[0] not in lap:
            return f"arpeggio {n} plays {played}"
        start = lap.index(played[0])
        if played != [lap[(start + i) % len(lap)] for i in range(len(played))]:
            return f"arpeggio {n} plays {played}, not {lap} again and again"
        # The one that takes the place of another keeps its beat.
        times = ([] if run["rested"] else [before]) + [ms for ms, _ in notes]
        apart = [b - a for a, b in zip(times, times[1:])]
        off = max(abs(ms - times[0] - i * STEP_MS) for i, ms in enumerate(times))
        print(
            f"arpeggio {n}: {len(notes)} notes, {min(apart):.1f} to {max(apart):.1f} ms apart, "
            f"up to {off:.1f} ms off the beat"
        )
        if off > JITTER_MS:
            return f"arpeggio {n} is not {STEP_MS:.0f} ms a note: {apart}"
        if len(run["changes"]) != (1 if n < 3 else 0):
            return f"arpeggio {n}: {len(run['changes'])} changes of patch"
        for index, ms in run["changes"]:
            if min(index, len(notes) - index) < AROUND:
                return f"arpeggio {n}: the patch changed at note {index} of {len(notes)}"
            loud = max((p for at, p in peaks if ms <= at <= notes[-1][0]), default=0.0)
            print(f"arpeggio {n}: note {index} on has the new patch, peak {loud:.3f}")
            if loud < SOUNDS:
                return f"arpeggio {n}: the new patch is silent"
        before = notes[-1][0]
    if peaks[-1][0] - before < 1000:
        return "the probe ends within a second of the last note"
    return None


def history(runs):
    """An error message, or None when today's file holds what `runs` leave."""
    path = day_file(LOCAL)
    if not path.is_file():
        return f"no history file {path}"
    kept = tracks(path.read_bytes())
    print(f"history: {kept}")
    if len(kept) != len(runs):
        return f"{len(kept)} entries in the history, not {len(runs)}"
    for (_, pitches), run, whole in zip(kept, runs, (True, False, False)):
        played = [pitch for _, pitch in run["notes"]]
        if pitches != (played if whole else played[-len(LAP_Z) :]):
            return f"the history holds {pitches} of {played}"
    return None


def key(scan, down):
    send(key_input(scan=scan, flags=KEYEVENTF_SCANCODE | (0 if down else KEYEVENTF_KEYUP)))


def tap(scan, ctrl=False):
    if ctrl:
        send(key_input(vk=VK_CONTROL))
    key(scan, True)
    time.sleep(0.05)
    key(scan, False)
    if ctrl:
        send(key_input(vk=VK_CONTROL, flags=KEYEVENTF_KEYUP))


def pane():
    return "arpeggio" in root_views(read_layout(LOCAL))


def hold_saved():
    try:
        path = LOCAL / "audio-plugin-keyboard" / "status.json"
        return json.loads(path.read_text(encoding="utf-8"))["arpeggio"]["hold"]
    except (OSError, ValueError, KeyError):
        return False


class Places(Probe):
    """The probe with where the `hold` checkbox is."""

    hold = None

    def lines(self):
        found = super().lines()
        for _, line in found:
            if line.startswith("hold "):
                self.hold = tuple(float(v) for v in line.split()[1:])
        return found


def random(probe):
    """Space, then a while with the patch it chose; returns an error or None."""
    probe.lines()
    tap(SCAN_SPACE)
    played = wait_random(probe, PATCH_TIMEOUT)
    if played is None:
        return f"no random patch played {PATCH_TIMEOUT:.0f} s after Space"
    print(f"Space: {played[1]}")
    time.sleep(1.5)
    return None


def play(hwnd, probe):
    """The steps up to closing the pane; returns an error or None."""
    error = unreached(LOCAL) or probe.wait_settled()
    if error:
        return error
    if not bring_to_front(hwnd):
        return "the keyboard window did not come to the front"
    time.sleep(0.2)
    tap(SCAN_TAB)
    tap(SCAN_A, ctrl=True)
    if not wait_for(pane):
        return "Ctrl+A did not add the arpeggio pane"
    time.sleep(0.5)

    key(SCAN_Z, True)
    try:
        time.sleep(1.0)
        error = random(probe)
    finally:
        key(SCAN_Z, False)
    if error:
        return error
    time.sleep(1.0)

    probe.lines()
    if probe.hold is None:
        return "no hold line in the probe file"
    point = wintypes.POINT(*(round(v) for v in probe.hold))
    user32.ClientToScreen(hwnd, ctypes.byref(point))
    user32.SetCursorPos(point.x, point.y)
    time.sleep(0.1)
    send(mouse_input(MOUSEEVENTF_LEFTDOWN))
    time.sleep(0.05)
    send(mouse_input(MOUSEEVENTF_LEFTUP))
    if not wait_for(hold_saved):
        return "the click did not turn hold on"
    tap(SCAN_Z)
    time.sleep(1.0)
    error = random(probe)
    if error:
        return error
    e2e_companions.SHOTS = BASE
    print(f"screenshot: {e2e_companions.shoot(hwnd, 'arpeggio')}")
    tap(SCAN_X)
    time.sleep(1.5)
    tap(SCAN_ESCAPE)
    time.sleep(1.5)
    tap(SCAN_A, ctrl=True)
    if not wait_for(lambda: not pane()):
        return "Ctrl+A did not close the arpeggio pane"
    return None


def main():
    sys.stdout.reconfigure(errors="backslashreplace", line_buffering=True)
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    # Physical pixels, as the app writes the places of the controls.
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    day_file(LOCAL).unlink(missing_ok=True)
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    probe = Places(PROBE)
    try:
        hwnd = wait_window(process)
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        error = play(hwnd, probe) or e2e_palette.close(process, hwnd)
        if not error:
            runs, peaks, broken = read_probe(PROBE)
            error = judge(runs, peaks, broken) or history(runs)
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


if __name__ == "__main__":
    sys.exit(main())
