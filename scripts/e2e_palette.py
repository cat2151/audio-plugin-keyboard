"""Run commands from the command palette by real keys, and watch the layout, the output and the history.

The exe runs with LOCALAPPDATA under target/e2e/palette (kept between runs, see e2e_launch.py);
the layout file it writes there shows the child took the value. Keys go in by scancode, so the
app gets both the key and its text, as from a keyboard with the IME off, and once the app has
settled (see e2e_keys.py).
1. At start the layout file is written with the default layout: `chain` and `keyboard`.
2. Ctrl+Shift+P, `piano`, Enter puts `piano` in `[root]` within a second.
3. Ctrl+Shift+P, `rand`, Enter asks for a random patch: its plugin is saved in workspace.mid
   (see e2e_random.py). The Note On of `z` then reaches a chain within 300 ms of the press, and
   a peak > 0.01 shows up within 3 s: a random patch may rise slowly, which is not the app's delay.
4. The app is started again with the layout file holding only the settings pane in a
   `[[window]]`. In that OS window, Ctrl+Shift+P, `piano`, Enter puts `piano` in `[root]` within
   a second: the window's own palette ran `Settings: Open piano`.
5. After the app has closed and started again, `recent[0]` of command-palette-history.json is
   `Settings/open-piano`.
"""

import json
import os
import subprocess
import sys
import time

import e2e_random
from e2e_companions import VK_CONTROL
from e2e_expression import VK_SHIFT
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    HOLD,
    LOUD,
    QUIET,
    SCAN_Z,
    SOUND_WITHIN,
    Probe,
    bring_to_front,
    key_input,
    send,
    wait_settled,
)
from e2e_launch import (
    EXE,
    EXIT_TIMEOUT,
    ROOT,
    TITLE,
    WM_CLOSE,
    find,
    forget_workspace,
    is_default,
    layout_path,
    read_layout,
    root_views,
    unreached,
    user32,
    wait_for,
    wait_window,
    window_views,
)

LOCAL = ROOT / "target" / "e2e" / "palette" / "local"
PROBE = ROOT / "target" / "e2e" / "palette" / "probe.txt"
HISTORY = LOCAL / "audio-plugin-keyboard" / "command-palette-history.json"
WITHIN = 1.0
PATCH_SOUND_WITHIN = 3.0
SETTINGS = "設定"
FLOATING = '[root]\nview = "keyboard"\n\n[[window]]\nview = "settings"\n'
NOTE_ON = 0x20900000
SCAN_P = 0x19
SCAN_ENTER = 0x1C
SCANS = {
    "a": 0x1E, "d": 0x20, "e": 0x12, "f": 0x21, "i": 0x17, "l": 0x26, "m": 0x32, "n": 0x31,
    "o": 0x18, "p": 0x19, "r": 0x13, "s": 0x1F, "u": 0x16,
}


def tap(scan, modifiers=(), flags=0):
    down = [key_input(vk=vk) for vk in modifiers]
    up = [key_input(vk=vk, flags=KEYEVENTF_KEYUP) for vk in reversed(modifiers)]
    send(
        *down,
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | flags),
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP | flags),
        *up,
    )
    time.sleep(0.05)


def run(query):
    """Ctrl+Shift+P, the query, Enter."""
    tap(SCAN_P, (VK_CONTROL, VK_SHIFT))
    time.sleep(0.3)
    for letter in query:
        tap(SCANS[letter])
    time.sleep(0.2)
    tap(SCAN_ENTER)


def timed(test, timeout=WITHIN):
    """Seconds until `test` holds, or None after `timeout`."""
    start = time.monotonic()
    held = wait_for(test, timeout)
    took = time.monotonic() - start
    return took if held and took <= timeout else None


def in_root(view):
    return view in root_views(read_layout(LOCAL))


def start():
    """The process and its keyboard window, or (process, None)."""
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    return process, wait_window(process)


def close(process, hwnd):
    """WM_CLOSE to the keyboard window; returns an error or None."""
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
    try:
        code = process.wait(timeout=EXIT_TIMEOUT)
    except subprocess.TimeoutExpired:
        return f"still running {EXIT_TIMEOUT:.0f} s after WM_CLOSE"
    return None if code == 0 else f"exit code {code}"


def first_run(pid, hwnd):
    """Steps 1 to 3; returns an error or None."""
    probe = Probe(PROBE)
    try:
        error = unreached(LOCAL) or probe.wait_settled()
        if error:
            return error
        layout = read_layout(LOCAL)
        if not is_default(layout):
            return f"1: at start the layout is {layout}"
        print(f"1: views {root_views(layout)} in {layout_path(LOCAL)}")
        if not bring_to_front(hwnd):
            return "the keyboard window did not come to the front"
        time.sleep(0.2)
        run("piano")
        took = timed(lambda: in_root("piano"))
        if took is None:
            return f"2: `piano` did not put the piano in [root] within a second: {read_layout(LOCAL)}"
        print(f"2: Ctrl+Shift+P piano Enter -> piano in [root] after {took:.2f} s")
        if e2e_random.plugin_saved(LOCAL):
            return "3: workspace.mid names a plugin before `rand`"
        run("rand")
        started = time.monotonic()
        while not e2e_random.plugin_saved(LOCAL):
            probe.lines()
            if time.monotonic() - started > e2e_random.PATCH_TIMEOUT:
                return f"3: no plugin in workspace.mid {e2e_random.PATCH_TIMEOUT:.0f} s after `rand`"
            time.sleep(0.1)
        print(f"3: Ctrl+Shift+P rand Enter -> a plugin in workspace.mid after {time.monotonic() - started:.1f} s")
        if probe.wait_peak(lambda p: p < QUIET, 2.0) is None:
            return "3: not silent before z"
        # A random patch may ring on for seconds after the release, so only the sound is timed.
        pressed = time.monotonic()
        send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE))
        sound = probe.wait_peak(lambda p: p > LOUD, PATCH_SOUND_WITHIN)
        time.sleep(HOLD)
        send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP))
        note_on = next(
            (
                seen - pressed
                for seen, _, w in probe.words
                if seen > pressed and w & 0xFFF00000 == NOTE_ON and w & 0x7F
            ),
            None,
        )
        patch = e2e_random.clap_paths(LOCAL)
        if note_on is None or note_on > SOUND_WITHIN:
            return f"3: z: {patch}: Note On after {note_on} s, not within {SOUND_WITHIN} s of the press"
        if sound is None:
            return f"3: z: {patch}: no peak > {LOUD} within {PATCH_SOUND_WITHIN} s of the press"
        print(f"3: z: {patch}: Note On after {note_on * 1000:.0f} ms, peak > {LOUD} after {sound * 1000:.0f} ms")
        return None
    finally:
        probe.close()


def floating_run(pid, hwnd):
    """Step 4; returns an error or None."""
    if not wait_for(lambda: find(pid, SETTINGS), 10.0):
        return f"4: no '{SETTINGS}' window: {read_layout(LOCAL)}"
    error = wait_settled(PROBE)
    if error:
        return f"4: {error}"
    layout = read_layout(LOCAL)
    if in_root("piano") or window_views(layout) != [["settings"]]:
        return f"4: at start the layout is {layout}"
    if not bring_to_front(find(pid, SETTINGS)):
        return f"4: the '{SETTINGS}' window did not come to the front"
    time.sleep(0.2)
    run("piano")
    took = timed(lambda: in_root("piano"))
    if took is None:
        return f"4: `piano` in the settings window did not put the piano in [root]: {read_layout(LOCAL)}"
    print(f"4: in the '{SETTINGS}' window, Ctrl+Shift+P piano Enter -> piano in [root] after {took:.2f} s")
    return None


def history_run(pid, hwnd):
    """Step 5; returns an error or None."""
    time.sleep(1.5)
    try:
        recent = json.loads(HISTORY.read_text(encoding="utf-8"))["recent"]
    except (OSError, ValueError, KeyError) as e:
        return f"5: cannot read {HISTORY}: {e}"
    if not recent or recent[0] != "Settings/open-piano":
        return f"5: recent is {recent}"
    print(f"5: restart -> recent {recent}")
    return None


def main():
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    HISTORY.unlink(missing_ok=True)
    process = None
    try:
        for run_steps in (first_run, floating_run, history_run):
            if run_steps is floating_run:
                forget_workspace(LOCAL)
                layout_path(LOCAL).write_text(FLOATING, encoding="utf-8")
            process, hwnd = start()
            if hwnd is None:
                print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
                return 1
            error = run_steps(process.pid, hwnd) or close(process, hwnd)
            if error:
                print(f"FAIL: {error}")
                return 1
        print("PASS")
        return 0
    finally:
        if process is not None and process.poll() is None:
            process.kill()
            process.wait()


if __name__ == "__main__":
    sys.exit(main())
