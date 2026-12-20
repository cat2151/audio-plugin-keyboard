"""The keys played go to today's history file, as phrases and as a Loop take.

Used by e2e_keys.py --history. `check` plays `z x c` and waits out the phrase; then Ctrl+R
(Loop) and Space count in: a metronome peak shows up with no key held; after the count-in `z`
is played and Esc commits it, after which no peak shows up for two beats (the metronome stops);
Ctrl+R goes back to Free. `verify` reads the file after the app has closed: entry #1 is the
`z x c` phrase, #2 the `z` phrase and #3 the take of that `z`. The file is removed by name
before the run.
"""

import datetime
import time

from e2e_companions import VK_CONTROL

SCAN_Z, SCAN_X, SCAN_C = 0x2C, 0x2D, 0x2E
SCAN_R = 0x13
SCAN_SPACE = 0x39
SCAN_ESCAPE = 0x01
HOLD = 0.15
# Longer than the app's 2 s gap, so the keys after it are another phrase.
SILENCE = 3.0
CLICK_WITHIN = 1.0
# One 4/4 bar at the default 120 BPM, and some.
COUNT_IN = 2.3
LOUD = 0.01
QUIET = 0.001
# Two beats at the default 120 BPM.
AFTER_STOP = 1.0
EXPECTED = [("#1 Phrase", [60, 62, 64]), ("#2 Phrase", [60]), ("#3 Take", [60])]


def day_file(local):
    """Today's history file under the scratch LOCALAPPDATA."""
    name = f"{datetime.date.today():%Y-%m-%d}.mid"
    return local / "audio-plugin-keyboard" / "history" / name


def check(probe, send, key_input, scancode, keyup):
    """Returns an error message or None."""

    def tap(scan, modifiers=(), hold=0.0):
        send(*[key_input(vk=vk) for vk in modifiers], key_input(scan=scan, flags=scancode))
        time.sleep(hold)
        up = [key_input(vk=vk, flags=keyup) for vk in reversed(modifiers)]
        send(key_input(scan=scan, flags=scancode | keyup), *up)

    for scan in (SCAN_Z, SCAN_X, SCAN_C):
        tap(scan, hold=HOLD)
        time.sleep(0.05)
    time.sleep(SILENCE)
    tap(SCAN_R, (VK_CONTROL,))
    time.sleep(0.2)
    if probe.wait_peak(lambda p: p < QUIET, 2.0) is None:
        return "not silent before Rec"
    tap(SCAN_SPACE)
    click = probe.wait_peak(lambda p: p > LOUD, CLICK_WITHIN)
    if click is None:
        return f"no metronome peak > {LOUD} within {CLICK_WITHIN} s of Space in Loop"
    print(f"Loop Rec: metronome peak after {click * 1000:.0f} ms")
    time.sleep(COUNT_IN)
    tap(SCAN_Z, hold=HOLD)
    time.sleep(0.3)
    tap(SCAN_ESCAPE)
    # The note's release and a click on its way may still sound; then two beats pass silently.
    time.sleep(0.3)
    probe.lines()
    click = probe.wait_peak(lambda p: p > LOUD, AFTER_STOP)
    if click is not None:
        return f"a peak > {LOUD} {click:.2f} s after Esc: the metronome did not stop"
    print(f"Esc: no peak > {LOUD} for {AFTER_STOP} s")
    tap(SCAN_R, (VK_CONTROL,))
    time.sleep(0.2)
    return None


def read_vlq(data, at):
    value = 0
    while True:
        byte = data[at]
        at += 1
        value = (value << 7) | (byte & 0x7F)
        if byte < 0x80:
            return value, at


def tracks(data):
    """(name, [note-on pitches]) of each track of a Standard MIDI File."""
    if data[:4] != b"MThd":
        raise ValueError("not a Standard MIDI File")
    count = int.from_bytes(data[10:12], "big")
    at = 14
    found = []
    for _ in range(count):
        if data[at : at + 4] != b"MTrk":
            raise ValueError(f"no track chunk at {at}")
        length = int.from_bytes(data[at + 4 : at + 8], "big")
        body = data[at + 8 : at + 8 + length]
        at += 8 + length
        name, pitches, i, status = None, [], 0, 0
        while i < len(body):
            _, i = read_vlq(body, i)
            if body[i] & 0x80:
                status = body[i]
                i += 1
            if status == 0xFF:
                kind = body[i]
                size, i = read_vlq(body, i + 1)
                if kind == 0x03:
                    name = body[i : i + size].decode("utf-8")
                i += size
            elif status in (0xF0, 0xF7):
                size, i = read_vlq(body, i)
                i += size
            else:
                size = 1 if status & 0xF0 in (0xC0, 0xD0) else 2
                if status & 0xF0 == 0x90 and body[i + 1] > 0:
                    pitches.append(body[i])
                i += size
        found.append((name, pitches))
    return found


def verify(local):
    """An error message, or None when the file starts with the expected entries."""
    path = day_file(local)
    if not path.is_file():
        return f"no history file {path}"
    entries = tracks(path.read_bytes())
    print(f"history: {entries}")
    if entries[: len(EXPECTED)] != EXPECTED:
        return f"the history does not start with {EXPECTED}"
    return None
