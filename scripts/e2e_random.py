"""The `--random` step of e2e_keys.py: F2 and the drum rows in the real app.

`check`: F2 on the first container (Init Saw); the app reads cmrt's patch catalog after the
first frame, prepares a random installed patch and plays it, writes `random <plugins> <plugin id>`
to the probe file, and its autosave then writes the patch's plugin into workspace.mid (Init Saw
has none, so no `.clap` path is in the file before). F2 is pressed 12 times, each after the last
patch played: with 3 or more candidate plugins, 3 or more of them play and Dexed at most 6 times.
Then Ctrl+Shift+N, Down, Enter create a Drum container, which plays Init Saw until its four
rows are open; `z` is held again and again until the output falls silent while it is held,
which a drum hit does and a held Init Saw does not.
The catalog is cmrt's own under the real local app data (cmrt finds it through the known folder,
not LOCALAPPDATA); the app only reads it.
"""

import re
import time

from e2e_companions import KEYEVENTF_EXTENDEDKEY, VK_CONTROL
from e2e_expression import VK_SHIFT

SCAN_F2 = 0x3C
SCAN_Z = 0x2C
SCAN_N = 0x31
SCAN_DOWN = 0x50
SCAN_ENTER = 0x1C
# Reading the catalog and preparing a patch: seconds for the slow plugins.
PATCH_TIMEOUT = 30.0
# Past the autosave's one-second interval.
SAVED_WITHIN = 1.5
PRESSES = 12
# Plugins are equally likely: 12 presses among 3 or more plugins show 3 of them, and Dexed
# (expected 12 / plugins) at most half the time.
MIN_PLUGINS = 3
MAX_DEXED = 6
DEXED = "com.digital-suburban.dexed"
# A `.clap` bundle path as the container's meta text holds it.
CLAP = re.compile(rb'[A-Za-z]:[^"\x00-\x1f]*?\.clap', re.IGNORECASE)
# The drum container's Init Saw, then its four rows, about 0.6 s each.
ROWS_TIMEOUT = 20.0
HOLD = 1.5
LOUD = 0.01
QUIET = 0.001


def workspace(local):
    return local / "audio-plugin-keyboard" / "workspace.mid"


def plugin_saved(local):
    path = workspace(local)
    return path.is_file() and b".clap" in path.read_bytes()


def clap_paths(local):
    """The distinct `.clap` paths workspace.mid names."""
    path = workspace(local)
    if not path.is_file():
        return []
    found = set(CLAP.findall(path.read_bytes()))
    return sorted(p.decode("utf-8", "backslashreplace") for p in found)


def wait_random(probe, timeout):
    """(plugins, plugin id) of the next `random` probe line, or None after `timeout` s."""
    started = time.monotonic()
    while time.monotonic() - started < timeout:
        for _, line in probe.lines():
            if line.startswith("random "):
                _, plugins, plugin_id = line.split(" ", 2)
                return int(plugins), plugin_id
        time.sleep(0.05)
    return None


def presses(local, probe, f2):
    """F2 `PRESSES` times, each after the last patch played; returns an error message or None."""
    chosen = []
    plugins = None
    for n in range(PRESSES):
        started = time.monotonic()
        f2()
        played = wait_random(probe, PATCH_TIMEOUT)
        if played is None:
            return f"F2 #{n + 1}: no random patch played {PATCH_TIMEOUT:.0f} s after F2"
        plugins, plugin_id = played
        if n == 0:
            print(f"F2: {plugins} candidate plugins")
        # The autosave writes workspace.mid at most once a second.
        deadline = time.monotonic() + SAVED_WITHIN
        paths = clap_paths(local)
        while not paths and time.monotonic() < deadline:
            time.sleep(0.1)
            paths = clap_paths(local)
        time.sleep(max(0.0, deadline - time.monotonic()))
        paths = clap_paths(local)
        if len(paths) != 1:
            return f"F2 #{n + 1}: workspace.mid names {paths}, not one .clap"
        elapsed = time.monotonic() - started
        print(f"F2 #{n + 1}: {plugin_id} ({paths[0]}) after {elapsed:.1f} s")
        chosen.append((plugin_id, paths[0]))
    distinct = {plugin_id for plugin_id, _ in chosen}
    dexed = sum(1 for plugin_id, _ in chosen if plugin_id == DEXED)
    wanted = min(MIN_PLUGINS, plugins)
    print(f"F2: {len(distinct)} distinct plugins, Dexed {dexed} of {PRESSES}")
    if len(distinct) < wanted:
        return f"only {len(distinct)} distinct plugins in {PRESSES} presses, wanted {wanted}"
    if plugins >= MIN_PLUGINS and dexed > MAX_DEXED:
        return f"Dexed {dexed} of {PRESSES} presses, wanted at most {MAX_DEXED}"
    return None


def check(local, probe, send, key_input, scancode, keyup):
    """Returns an error message or None."""

    def tap(scan, modifiers=(), flags=0):
        down = [key_input(vk=vk) for vk in modifiers]
        up = [key_input(vk=vk, flags=keyup) for vk in reversed(modifiers)]
        send(
            *down,
            key_input(scan=scan, flags=scancode | flags),
            key_input(scan=scan, flags=scancode | flags | keyup),
            *up,
        )

    if plugin_saved(local):
        return "workspace.mid names a plugin before F2"
    error = presses(local, probe, lambda: tap(SCAN_F2))
    if error:
        return error
    tap(SCAN_N, (VK_CONTROL, VK_SHIFT))
    time.sleep(0.3)
    tap(SCAN_DOWN, flags=KEYEVENTF_EXTENDEDKEY)
    tap(SCAN_ENTER)
    started = time.monotonic()
    while time.monotonic() - started < ROWS_TIMEOUT:
        if probe.wait_peak(lambda p: p < QUIET, 2.0) is None:
            return "the drum container is not silent before z"
        send(key_input(scan=SCAN_Z, flags=scancode))
        loud = probe.wait_peak(lambda p: p > LOUD, 0.5)
        # Silent while still held: a drum hit, not Init Saw.
        silent = None if loud is None else probe.wait_peak(lambda p: p < QUIET, HOLD)
        send(key_input(scan=SCAN_Z, flags=scancode | keyup))
        if silent is not None:
            print(
                f"drum z: loud after {loud * 1000:.0f} ms, silent while held after "
                f"{silent * 1000:.0f} ms, {time.monotonic() - started:.1f} s after creating"
            )
            return None
    return f"the drum container's z still held its sound {ROWS_TIMEOUT:.0f} s after creating it"
