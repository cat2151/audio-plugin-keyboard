"""The `--kit` step of e2e_keys.py: a Drum Kit container in the real app.

`check`, with the keyboard window in front: Ctrl+Shift+N, Down, Down, Enter ask for a Drum
Kit container. The app runs cat-plugin-player without a window twice (the default kit, then
its state) and adds the container; its autosave then writes the kit's meta (`"kit"`) into
workspace.mid. `z` is pressed until the probe shows Note On 36 (the kit's bottom row) on a lane
other than the first container's, with a peak > 0.01 (the kit's instrument sounds). Tab
(Chromatic) and Up then make `z` Note On 48: the kit's notes an octave up. Ctrl+T shows the
player's `Drum kits` window (a screenshot goes to target/e2e/keys/kit.png); the caller waits
for the player to end with the keyboard. The player runs on its real data (see e2e_resident.py).
The step is skipped when the sibling repo's release build of the player is missing.
"""

import json
import time

from e2e_companions import KEYEVENTF_EXTENDEDKEY, VK_CONTROL, shoot, wait_for
from e2e_expression import VK_SHIFT
from e2e_launch import windows
from e2e_resident import PLAYER, children

SCAN_N = 0x31
SCAN_DOWN = 0x50
SCAN_UP = 0x48
SCAN_ENTER = 0x1C
SCAN_TAB = 0x0F
SCAN_Z = 0x2C
SCAN_T = 0x14
# Two windowless runs of the player and the kit's chain: seconds for a sampler.
CREATE = 60.0
SHOW = 60.0
LOUD = 0.01
KIT_WINDOW = "Drum kits"


def kit_saved(local):
    path = local / "audio-plugin-keyboard" / "workspace.mid"
    return path.is_file() and b'"kit"' in path.read_bytes()


def note_on(word):
    """The pitch a Note On word starts, or None."""
    if word & 0xFFFF0000 == 0x20900000 and word & 0x7F:
        return (word >> 8) & 0x7F
    return None


def check(local, probe, pid, send, key_input, scancode, keyup):
    """Returns (error or None, the player's process id or None)."""
    if not PLAYER.is_file():
        print(f"kit: SKIP, {PLAYER.name} is not built in the sibling repo")
        return None, None

    def tap(scan, modifiers=(), flags=0):
        down = [key_input(vk=vk) for vk in modifiers]
        up = [key_input(vk=vk, flags=keyup) for vk in reversed(modifiers)]
        send(
            *down,
            key_input(scan=scan, flags=scancode | flags),
            key_input(scan=scan, flags=scancode | flags | keyup),
            *up,
        )

    def z_starts():
        """Taps z and gives the (lane, pitch) of the Note Ons it sent, and whether it sounded."""
        probe.lines()
        seen = len(probe.words)
        send(key_input(scan=SCAN_Z, flags=scancode))
        loud = probe.wait_peak(lambda p: p > LOUD, 0.5)
        send(key_input(scan=SCAN_Z, flags=scancode | keyup))
        time.sleep(0.3)
        probe.lines()
        started = [(lane, note_on(w)) for _, lane, w in probe.words[seen:] if note_on(w)]
        return started, loud

    first, _ = z_starts()
    if not first:
        return "z sent no Note On before the kit", None
    first_lane = first[0][0]
    tap(SCAN_N, (VK_CONTROL, VK_SHIFT))
    time.sleep(0.3)
    tap(SCAN_DOWN, flags=KEYEVENTF_EXTENDEDKEY)
    tap(SCAN_DOWN, flags=KEYEVENTF_EXTENDEDKEY)
    tap(SCAN_ENTER)
    started = time.monotonic()
    while True:
        if time.monotonic() - started > CREATE:
            return f"no kit container played z {CREATE:.0f} s after asking for it", None
        notes, loud = z_starts()
        kit = [(lane, pitch) for lane, pitch in notes if lane != first_lane]
        if kit and loud is not None:
            break
        time.sleep(0.5)
    print(
        f"kit: z is {kit} with a peak > {LOUD} {time.monotonic() - started:.1f} s after "
        f"asking; workspace.mid holds the kit: {kit_saved(local)}"
    )
    if kit[0][1] != 36:
        return f"the kit's z started {kit[0][1]}, not its bottom row 36", None
    if not wait_for(lambda: kit_saved(local), 3.0):
        return "workspace.mid holds no kit meta", None
    tap(SCAN_TAB)
    tap(SCAN_UP, flags=KEYEVENTF_EXTENDEDKEY)
    time.sleep(0.2)
    notes, loud = z_starts()
    print(f"kit: after Tab and Up, z is {notes}, peak > {LOUD}: {loud is not None}")
    if [p for _, p in notes] != [48]:
        time.sleep(1.2)
        status = local / "audio-plugin-keyboard" / "status.json"
        mode = json.loads(status.read_text(encoding="utf-8"))["settings"]
        return f"after Tab and Up the kit's z started {notes}, not 48 (settings {mode})", None
    tap(SCAN_T, (VK_CONTROL,))
    if not wait_for(lambda: children(pid, PLAYER.name), 10.0):
        return "Ctrl+T started no cat-plugin-player", None
    player = children(pid, PLAYER.name)[0]
    shown = lambda: [w for w in windows(player) if w[1] == KIT_WINDOW]
    if not wait_for(shown, SHOW):
        titles = [t for _, t in windows(player) if t]
        return f"no '{KIT_WINDOW}' window of the player within {SHOW:.0f} s: {titles}", player
    print(f"kit: Ctrl+T showed '{KIT_WINDOW}'; screenshot: {shoot(shown()[0][0], 'kit')}")
    return None, player
