"""Launch the release exe, wait for its window, close it with WM_CLOSE and check the exit.

PASS: the window appears, the audio stream writes peaks to the probe file, the layout file
shows up under LOCALAPPDATA, and after WM_CLOSE the process exits with code 0 within 10 s.
The exe runs with LOCALAPPDATA under target/e2e, so the author's data is never touched.
That directory is kept between runs (and never deleted here): the Surge data home inside
it contains junctions into the real Surge data, which a recursive delete could follow. The
workspace files the app resumes from are removed by name before each run, so every run starts
as a new keyboard.
With --measure, the exe starts several times from a one- and a three-container workspace and
the medians of its startup trace are printed instead (see e2e_measure.py).
"""

import argparse
import ctypes
import ctypes.wintypes as wintypes
import os
import subprocess
import sys
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = ROOT / "target" / "release" / "audio-plugin-keyboard.exe"
LOCAL = ROOT / "target" / "e2e" / "launch" / "local"
PROBE = ROOT / "target" / "e2e" / "launch" / "probe.txt"
PROBE_TIMEOUT = 10.0
TITLE = "Virtual MIDI keyboard"
WINDOW_TIMEOUT = 60.0
EXIT_TIMEOUT = 10.0
LAYOUT_TIMEOUT = 10.0
# The views of the default layout, in their order.
DEFAULT = ["chain", "keyboard"]
WM_CLOSE = 0x0010

user32 = ctypes.WinDLL("user32", use_last_error=True)
ENUM_WINDOWS = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
GW_OWNER = 4
user32.GetWindow.restype = wintypes.HWND
user32.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
user32.GetForegroundWindow.restype = wintypes.HWND


def windows(pid):
    """Visible top-level windows of `pid`, as (hwnd, title)."""
    found = []

    def visit(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            title = ctypes.create_unicode_buffer(256)
            user32.GetWindowTextW(hwnd, title, 256)
            found.append((hwnd, title.value))
        return True

    user32.EnumWindows(ENUM_WINDOWS(visit), 0)
    return found


def forget_workspace(local):
    """Removes what the app resumes from under `local`, file by file."""
    for name in ("workspace.mid", "status.json", "layout-auto.toml"):
        (local / "audio-plugin-keyboard" / name).unlink(missing_ok=True)


def layout_path(local):
    return local / "audio-plugin-keyboard" / "layout-auto.toml"


def unreached(local):
    """An error unless the app writes its layout under `local`, where `forget_workspace`
    removed it: the child took LOCALAPPDATA."""
    if wait_for(lambda: layout_path(local).is_file(), LAYOUT_TIMEOUT):
        return None
    return f"no {layout_path(local)} was written: LOCALAPPDATA did not reach the app"


def read_layout(local):
    """The app's `layout-auto.toml` under `local` as a table, or None while absent or broken."""
    try:
        return tomllib.loads(layout_path(local).read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError):
        return None


def views(node):
    """The view names of a `[root]` or `[[window]]` table, in their order."""
    if not isinstance(node, dict):
        return []
    found = [node["view"]] if "view" in node else []
    for kind in ("row", "column", "tabs", "grid"):
        for child in node.get(kind, []):
            found += views(child)
    return found


def root_views(layout):
    return views((layout or {}).get("root", {}))


def window_views(layout):
    """The view names of each `[[window]]`."""
    return [views(w) for w in (layout or {}).get("window", [])]


def is_default(layout):
    return root_views(layout) == DEFAULT and not window_views(layout)


def folded(layout, view):
    """Whether the tabs holding `view` are folded."""
    groups = (layout or {}).get("folded_tabs", [])
    return any(view in [t.get("view") for t in group] for group in groups)


def find(pid, title):
    return next((h for h, t in windows(pid) if t == title), None)


def wait_for(test, timeout=5.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if test():
            return True
        time.sleep(0.05)
    return test()


def client_size(hwnd):
    r = wintypes.RECT()
    user32.GetClientRect(hwnd, ctypes.byref(r))
    return (r.right - r.left, r.bottom - r.top)


def wait_window(process):
    deadline = time.monotonic() + WINDOW_TIMEOUT
    while time.monotonic() < deadline:
        if process.poll() is not None:
            return None
        for hwnd, title in windows(process.pid):
            if title == TITLE:
                return hwnd
        time.sleep(0.1)
    return None


def wait_peaks(process):
    """Peak lines in the probe file once the audio callback has run, else None."""
    deadline = time.monotonic() + PROBE_TIMEOUT
    while time.monotonic() < deadline and process.poll() is None:
        if PROBE.is_file():
            peaks = [line for line in PROBE.read_text().splitlines() if line.startswith("peak ")]
            if peaks:
                return peaks
        time.sleep(0.1)
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--measure", action="store_true", help="print the startup times")
    if parser.parse_args().measure:
        import e2e_measure

        return e2e_measure.main()
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    started = time.monotonic()
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    try:
        hwnd = wait_window(process)
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        print(f"window after {time.monotonic() - started:.2f} s")
        peaks = wait_peaks(process)
        if peaks is None:
            print(f"FAIL: no audio callback peak in {PROBE}")
            return 1
        print(f"audio callback running ({len(peaks)} peak lines)")
        error = unreached(LOCAL)
        if error:
            print(f"FAIL: {error}")
            return 1
        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        closed = time.monotonic()
        try:
            code = process.wait(timeout=EXIT_TIMEOUT)
        except subprocess.TimeoutExpired:
            print(f"FAIL: still running {EXIT_TIMEOUT:.0f} s after WM_CLOSE")
            return 1
        print(f"exit code {code} after {time.monotonic() - closed:.2f} s")
        if code != 0:
            print("FAIL: exit code is not 0")
            return 1
        print("PASS")
        return 0
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()


if __name__ == "__main__":
    sys.exit(main())
