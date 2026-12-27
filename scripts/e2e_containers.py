"""The `--containers` step of e2e_keys.py: a new Drum container by its keys, and switching back.

Checks, with the keyboard window in front, from the UMP words the probe file shows: Ctrl+Shift+N,
Down, Enter create a Drum container whose chain joins the stream as lane 1; once its rows are
open (the app has settled again, see e2e_keys.py) its `z` plays
the kick (GM 36) there and is heard (peak > 0.01, then < 0.001 after the release); Left goes
back to the first container, whose `z` plays C4 on lane 0. A screenshot of the dialog goes to
target/e2e/keys/new-container.png.
"""

import time

from e2e_companions import KEYEVENTF_EXTENDEDKEY, VK_CONTROL, shoot
from e2e_expression import VK_SHIFT

SCAN_N = 0x31
SCAN_DOWN = 0x50
SCAN_LEFT = 0x4B
SCAN_ENTER = 0x1C
NOTE_ON = 0x20900000


def notes(probe, lane):
    """Pitches of the Note On words the probe file showed for `lane` so far."""
    return [
        w >> 8 & 0x7F
        for _, l, w in probe.words
        if l == lane and w & 0xFFF00000 == NOTE_ON and w & 0x7F
    ]


def check(keyboard, probe, scan_z, play, send, key_input, scancode, keyup):
    """`play(name, press, release)` checks a held key is heard; returns an error or None."""

    def tap(scan, modifiers=(), flags=0):
        down = [key_input(vk=vk) for vk in modifiers]
        up = [key_input(vk=vk, flags=keyup) for vk in reversed(modifiers)]
        send(
            *down,
            key_input(scan=scan, flags=scancode | flags),
            key_input(scan=scan, flags=scancode | flags | keyup),
            *up,
        )

    def z(pressed):
        send(key_input(scan=scan_z, flags=scancode | (0 if pressed else keyup)))

    def settle(seconds):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            probe.lines()
            time.sleep(0.02)

    settled = probe.settled
    tap(SCAN_N, (VK_CONTROL, VK_SHIFT))
    time.sleep(0.3)
    print(f"screenshot: {shoot(keyboard, 'new-container')}")
    tap(SCAN_DOWN, flags=KEYEVENTF_EXTENDEDKEY)
    tap(SCAN_ENTER)
    error = probe.wait_settled(settled) or play("drum z", lambda: z(True), lambda: z(False))
    if error:
        return error
    settle(0.2)
    if notes(probe, 1) != [36]:
        return f"the drum container's z played {notes(probe, 1)} on lane 1, not [36]"
    print(f"drum z: lane 1 Note On {notes(probe, 1)}")
    before = len(notes(probe, 0))
    tap(SCAN_LEFT, flags=KEYEVENTF_EXTENDEDKEY)
    time.sleep(0.2)
    z(True)
    time.sleep(0.2)
    z(False)
    settle(0.5)
    if notes(probe, 0)[before:] != [60]:
        return f"after Left, z played {notes(probe, 0)[before:]} on lane 0, not [60]"
    if notes(probe, 1) != [36]:
        return f"after Left, lane 1 played {notes(probe, 1)}"
    print(f"Left then z: lane 0 Note On {notes(probe, 0)[before:]}")
    return None
