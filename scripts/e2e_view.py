"""The keyboard pane's view survives a restart.

The exe runs with LOCALAPPDATA under target/e2e/view (kept between runs, see e2e_launch.py).
Keys go in by scancode once the app has settled, as in e2e_palette.py.
1. A new keyboard writes `"view": "Simple"` into status.json.
2. Ctrl+Shift+P, `full`, Enter writes `"view": "Full"` within 3 s; WM_CLOSE ends the app with
   exit code 0.
3. Started again, the app writes status.json anew (its first autosave) and it still holds
   `"view": "Full"` a second and a half later.
The ☰ row that switches the view is clicked in the headless tests (`keyboard::tests::view`).
"""

import json
import os
import subprocess
import sys
import time

import e2e_palette
from e2e_keys import bring_to_front, wait_settled
from e2e_launch import EXE, ROOT, TITLE, forget_workspace, wait_for, wait_window

LOCAL = ROOT / "target" / "e2e" / "view" / "local"
PROBE = ROOT / "target" / "e2e" / "view" / "probe.txt"
STATUS = LOCAL / "audio-plugin-keyboard" / "status.json"
SAVED_WITHIN = 3.0


def view():
    """The view status.json holds, or None while it is absent or unreadable."""
    try:
        return json.loads(STATUS.read_text(encoding="utf-8")).get("view")
    except (OSError, ValueError):
        return None


def start():
    """The process and its keyboard window, or (process, None)."""
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    return process, wait_window(process)


def first_run(hwnd):
    """Steps 1 and 2; returns an error or None."""
    if not wait_for(lambda: view() == "Simple", SAVED_WITHIN):
        return f"1: a new keyboard's status.json holds view {view()!r}, not 'Simple'"
    print("1: new keyboard -> view Simple")
    error = wait_settled(PROBE)
    if error:
        return error
    if not bring_to_front(hwnd):
        return "the keyboard window did not come to the front"
    time.sleep(0.2)
    e2e_palette.run("full")
    if not wait_for(lambda: view() == "Full", SAVED_WITHIN):
        return f"2: Ctrl+Shift+P full Enter left view {view()!r}"
    print("2: Ctrl+Shift+P full Enter -> view Full")
    return None


def second_run(started):
    """Step 3; returns an error or None."""
    rewritten = lambda: STATUS.is_file() and STATUS.stat().st_mtime > started
    if not wait_for(rewritten, SAVED_WITHIN):
        return "3: the restarted app did not write status.json"
    time.sleep(1.5)
    if view() != "Full":
        return f"3: after the restart status.json holds view {view()!r}"
    print("3: restart -> status.json written anew, view Full")
    return None


def main():
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    process = None
    try:
        for step in (first_run, second_run):
            started = time.time()
            process, hwnd = start()
            if hwnd is None:
                print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
                return 1
            error = first_run(hwnd) if step is first_run else second_run(started)
            error = error or e2e_palette.close(process, hwnd)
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
