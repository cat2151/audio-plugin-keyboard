"""The `--loop` step of e2e_keys.py: the phrase loop by its keys in the real app.

`check`: Ctrl+E, then `z` held briefly. From the probe's lane 0 words, the Loop replays the
Note On of `z` once per measure (2 s at the default 120 BPM) with no key pressed; Ctrl+Enter
keeps the Loop; Ctrl+E stops it, after which no Note On comes for a measure and the output
falls silent. `verify` reads the files after the app has closed: today's history file holds a
`Loop` entry of `z`, and the pins file pins it. Both files are removed by name before the run.
"""

import json
import time

from e2e_companions import VK_CONTROL
from e2e_phrases import day_file, tracks

SCAN_Z = 0x2C
SCAN_E = 0x12
SCAN_ENTER = 0x1C
HOLD = 0.1
MEASURE = 2.0
# Laps replayed after the capturing measure, and some.
LAPS = 2
QUIET = 0.001
NOTE_ON = 0x20900000
C4 = 60


def pins_file(local):
    return local / "audio-plugin-keyboard" / "history" / "pins.json"


def note_ons(probe, after):
    """Times the lane 0 Note On of C4 was seen after `after`."""
    probe.lines()
    return [
        seen
        for seen, lane, w in probe.words
        if lane == 0 and w & 0xFFF00000 == NOTE_ON and (w >> 8) & 0x7F == C4 and seen > after
    ]


def settle(probe, seconds):
    """Reads the probe while `seconds` pass, so each word is seen about when it was written."""
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        probe.lines()
        time.sleep(0.01)


def check(probe, send, key_input, scancode, keyup):
    """Returns an error message or None."""

    def tap(scan, modifiers=(), hold=0.0):
        send(*[key_input(vk=vk) for vk in modifiers], key_input(scan=scan, flags=scancode))
        time.sleep(hold)
        up = [key_input(vk=vk, flags=keyup) for vk in reversed(modifiers)]
        send(key_input(scan=scan, flags=scancode | keyup), *up)

    tap(SCAN_E, (VK_CONTROL,))
    settle(probe, 0.2)
    pressed = time.monotonic()
    tap(SCAN_Z, hold=HOLD)
    settle(probe, MEASURE * (1 + LAPS) + 0.5)
    ons = note_ons(probe, pressed - 0.05)
    shown = [f"{t - pressed:.2f}" for t in ons]
    print(f"phrase loop: Note On of z at {shown} s after the key")
    # The key itself, then one replay per lap.
    if len(ons) < 1 + LAPS:
        return f"the Loop did not replay z every measure: Note On at {shown} s"
    for earlier, later in zip(ons[1:], ons[2:]):
        if abs(later - earlier - MEASURE) > 0.1:
            return f"the Loop's laps are not a measure apart: {shown} s"
    tap(SCAN_ENTER, (VK_CONTROL,))
    settle(probe, 0.2)
    tap(SCAN_E, (VK_CONTROL,))
    stopped = time.monotonic()
    settle(probe, MEASURE + 0.3)
    late = note_ons(probe, stopped + 0.05)
    if late:
        return f"Note On of z {[f'{t - stopped:.2f}' for t in late]} s after Ctrl+E stopped it"
    if probe.wait_peak(lambda p: p < QUIET, 2.0) is None:
        return "not silent after Ctrl+E"
    print(f"Ctrl+E: no Note On for {MEASURE + 0.3:.1f} s, silent")
    return None


def verify(local):
    """An error message, or None when the kept Loop is in the history and pinned."""
    entries = tracks(day_file(local).read_bytes())
    loops = [(i + 1, name, pitches) for i, (name, pitches) in enumerate(entries)]
    loops = [x for x in loops if x[1] and x[1].endswith(" Loop")]
    print(f"history Loops: {loops}")
    if [pitches for _, _, pitches in loops] != [[C4]]:
        return f"the history does not hold one Loop of z: {entries}"
    path = pins_file(local)
    if not path.is_file():
        return f"no pins file {path}"
    pins = json.loads(path.read_text(encoding="utf-8"))
    print(f"pins: {pins}")
    expected = [{"date": day_file(local).stem, "number": loops[0][0]}]
    if pins != expected:
        return f"the pins are not {expected}"
    return None
