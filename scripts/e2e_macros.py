"""The Simple view's Macro rows sweep from the start in the real app; F3 stops them and F3 again
starts them.

The exe runs with LOCALAPPDATA under target/e2e/macros (kept between runs, see e2e_launch.py)
from a workspace.mid that the ignored test `workspace::tests::e2e_fixture_macros` writes: one
container of a patch with Macros. A new status opens the Simple view, which shows the rows.
The keys go in once the app has settled (see e2e_keys.py).
1. Surge XT `Basses/Bass 4.fxp` (Macro 1 to 6 on CC41 to CC46): `z` held for 3 s sends CC41 and
   CC42 with 3 or more values each; F3, then `z` held for 1 s sends no Macro CC word (CC41 to
   CC48); F3, then `z` held for 3 s sends CC41 and CC42 with 3 or more values each again.
2. The first Vaporizer2 patch of cmrt's catalog with Macros: `z` held for 3 s gives `macro`
   lines in the probe (the parameter values the audio callback sends) with 3 or more values.
   SKIP when the catalog has no installed Vaporizer2 patch with Macros.
"""

import os
import subprocess
import sys
import time

import e2e_palette
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    Probe,
    bring_to_front,
    key_input,
    send,
)
from e2e_launch import EXE, ROOT, TITLE, forget_workspace, unreached, wait_window

E2E = ROOT / "target" / "e2e" / "macros"
LOCAL = E2E / "local"
PROBE = E2E / "probe.txt"
SCAN_F3 = 0x3D
SCAN_Z = 0x2C
FIXTURE = "workspace::tests::e2e_fixture_macros"
MACRO_CCS = range(41, 49)
VAPORIZER2 = "Vaporizer2"


def write_fixture(patch):
    """Writes the fixture's workspace.mid; returns the cargo output when it failed, else None."""
    env = dict(os.environ, AUDIO_PLUGIN_KEYBOARD_FIXTURE=str(LOCAL / "audio-plugin-keyboard"))
    env.pop("AUDIO_PLUGIN_KEYBOARD_FIXTURE_PATCH", None)
    if patch:
        env["AUDIO_PLUGIN_KEYBOARD_FIXTURE_PATCH"] = patch
    command = ["cargo", "test", "--lib", FIXTURE, "--", "--ignored", "--exact", "--nocapture"]
    done = subprocess.run(
        command, cwd=ROOT, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace"
    )
    return None if done.returncode == 0 else done.stdout + done.stderr


def macro_ccs(probe, start):
    """{CC number: [values]} of the Macro CC words since the probe's word `start`."""
    found = {}
    for _, _, word in probe.words[start:]:
        controller = (word >> 8) & 0x7F
        if word & 0xFFFF0000 == 0x20B00000 and controller in MACRO_CCS:
            found.setdefault(controller, []).append(word & 0x7F)
    return found


class Run:
    """The exe from the fixture, with its probe."""

    def __init__(self):
        PROBE.unlink(missing_ok=True)
        env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
        self.process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
        self.probe = Probe(PROBE)
        self.macro_lines = []
        self.hwnd = None

    def start(self):
        """Waits for the window and for the app to settle; returns an error or None."""
        self.hwnd = wait_window(self.process)
        if self.hwnd is None:
            return f"no '{TITLE}' window (exit code {self.process.poll()})"
        error = unreached(LOCAL) or self.probe.wait_settled()
        if error:
            return error
        if not bring_to_front(self.hwnd):
            return "the keyboard window did not come to the front"
        self.settle(0.2)
        return None

    def lines(self):
        found = self.probe.lines()
        self.macro_lines += [l for _, l in found if l.startswith("macro ")]
        return found

    def settle(self, seconds):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            self.lines()
            time.sleep(0.02)

    def f3(self):
        send(
            key_input(scan=SCAN_F3, flags=KEYEVENTF_SCANCODE),
            key_input(scan=SCAN_F3, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP),
        )
        self.settle(0.3)

    def hold_z(self, seconds):
        """Holds `z`; returns the probe's word count and `macro` line count before it."""
        self.lines()
        before = (len(self.probe.words), len(self.macro_lines))
        send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE))
        self.settle(seconds)
        send(key_input(scan=SCAN_Z, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP))
        self.settle(0.1)
        return before

    def close(self):
        """Closes the window; returns an error or None."""
        self.probe.close()
        if self.process.poll() is None and self.hwnd is not None:
            return e2e_palette.close(self.process, self.hwnd)
        return None

    def kill(self):
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()


def swept(app, when):
    """`z` held 3 s sends CC41 and CC42 with 3 or more values each; returns an error or None."""
    start = app.hold_z(3.0)
    counts = {cc: len(set(v)) for cc, v in sorted(macro_ccs(app.probe, start[0]).items())}
    if any(counts.get(cc, 0) < 3 for cc in (41, 42)):
        return f"1: {when}, distinct values per Macro CC: {counts}"
    print(f"1: {when}, z held 3 s: distinct values per Macro CC {counts}")
    return None


def surge(app):
    """Step 1; returns an error or None."""
    error = swept(app, "at start")
    if error:
        return error
    app.f3()
    start = app.hold_z(1.0)
    stopped = macro_ccs(app.probe, start[0])
    if stopped:
        return f"1: after F3 the Macro CCs went on: {stopped}"
    print("1: F3, z held 1 s: no Macro CC")
    app.f3()
    return swept(app, "F3 again")


def vaporizer2(app):
    """Step 2; returns an error or None."""
    start = app.hold_z(3.0)
    lines = app.macro_lines[start[1] :]
    levels = {}
    for line in lines:
        _, _, number, level = line.split()
        levels.setdefault(int(number), set()).add(int(level))
    counts = {n: len(v) for n, v in sorted(levels.items())}
    if not counts or max(counts.values()) < 3:
        return f"2: at start, distinct parameter values per Macro: {counts}"
    print(f"2: at start, z held 3 s: distinct parameter values per Macro {counts}")
    return None


def step(patch, check):
    """Writes the fixture of `patch`, runs the exe and `check`; returns 'pass', 'skip' or an
    error."""
    forget_workspace(LOCAL)
    failed = write_fixture(patch)
    if failed is not None:
        if patch and f"no {patch} patch with Macros" in failed:
            return "skip"
        return f"the fixture of {patch or 'Surge XT'} failed:\n{failed[-2000:]}"
    app = Run()
    try:
        error = app.start() or check(app) or app.close()
    finally:
        app.kill()
    return error or "pass"


def main():
    sys.stdout.reconfigure(line_buffering=True)
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    surge_result = step(None, surge)
    if surge_result != "pass":
        print(f"FAIL: {surge_result}")
        return 1
    result = step(VAPORIZER2, vaporizer2)
    if result == "skip":
        print(f"2: SKIP, the catalog has no installed {VAPORIZER2} patch with Macros")
    elif result != "pass":
        print(f"FAIL: {result}")
        return 1
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
