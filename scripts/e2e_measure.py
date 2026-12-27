"""Startup times of the release exe, for `e2e_launch.py --measure`.

The exe writes its startup trace (`AUDIO_PLUGIN_KEYBOARD_STARTUP`, times from Rust main) and is
closed with WM_CLOSE; nothing is typed or clicked, and no window is brought to the front.
It starts RUNS times from a workspace of one container and RUNS times from one of three, and
prints the median of each stage. No threshold: the numbers are for the person who reads them.

PASS: every run writes its trace with the stages up to `all_chains_ready`, exits with code 0,
and the stages that are not needed to sound (history list, help, player, random-patch
catalog) are either missing or come after the first frame.

The one-container workspace is what a new keyboard saves when it closes; the three-container
one repeats its container track three times. Runs during which build processes (cargo, rustc,
link, cl, MSBuild) used more than one core are reported and left out of the medians.
"""

import os
import statistics
import struct
import subprocess
import threading
import time

import psutil

from e2e_launch import EXE, EXIT_TIMEOUT, ROOT, WM_CLOSE, forget_workspace, user32, wait_window

BASE = ROOT / "target" / "e2e" / "measure"
LOCAL = BASE / "local"
TRACE = BASE / "startup.csv"
RUNS = 5
TRACE_TIMEOUT = 30.0
REQUIRED = [
    "main",
    "first_chain_ready",
    "stream_built",
    "first_audio_callback",
    "first_chain_rendered",
    "first_frame",
    "all_chains_ready",
]
# Not needed to sound; the catalog is read after the first frame, the others on a key.
AFTER_FIRST_FRAME = ["catalog_requested", "history_read", "help_shown", "resident_requested"]
BUILD = {"cargo.exe", "rustc.exe", "link.exe", "cl.exe", "msbuild.exe"}
SAMPLE = 0.2


def app_dir():
    return LOCAL / "audio-plugin-keyboard"


def chunks(data):
    """The SMF header's fields and the track chunks of `data`."""
    if data[:4] != b"MThd":
        raise ValueError("not an SMF")
    length = struct.unpack(">I", data[4:8])[0]
    header = data[8 : 8 + length]
    at = 8 + length
    tracks = []
    while at < len(data):
        size = struct.unpack(">I", data[at + 4 : at + 8])[0]
        tracks.append(data[at : at + 8 + size])
        at += 8 + size
    return header, tracks


def repeated(data, times):
    """`data` with its only track written `times` times."""
    header, tracks = chunks(data)
    if len(tracks) != 1:
        raise ValueError(f"expected one container track, found {len(tracks)}")
    fmt, _, division = struct.unpack(">HHH", header[:6])
    head = b"MThd" + struct.pack(">IHHH", 6, fmt, times, division)
    return head + tracks[0] * times


class BuildLoad:
    """Samples the CPU of build processes while a run goes on."""

    def __init__(self):
        self.busiest = 0.0
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._watch, daemon=True)

    def __enter__(self):
        self._thread.start()
        return self

    def __exit__(self, *_):
        self._stop.set()
        self._thread.join()

    def _watch(self):
        seen = {}
        while not self._stop.wait(SAMPLE):
            total = 0.0
            for proc in psutil.process_iter(["name"]):
                if (proc.info["name"] or "").lower() not in BUILD:
                    continue
                try:
                    proc = seen.setdefault(proc.pid, proc)
                    total += proc.cpu_percent(None)
                except psutil.Error:
                    continue
            self.busiest = max(self.busiest, total)


def read_trace():
    stages = {}
    for line in TRACE.read_text().splitlines():
        if line.startswith("#") or line == "elapsed_ms,stage":
            continue
        ms, name = line.split(",")
        stages[name] = float(ms)
    return stages


def launch(env):
    """One start and close; the stages of its trace, or a reason it failed."""
    TRACE.unlink(missing_ok=True)
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    try:
        hwnd = wait_window(process)
        if hwnd is None:
            return f"no window (exit code {process.poll()})"
        deadline = time.monotonic() + TRACE_TIMEOUT
        while not TRACE.is_file() and time.monotonic() < deadline and process.poll() is None:
            time.sleep(0.05)
        if not TRACE.is_file():
            return "no startup trace"
        # The file is written in one call; wait for it to be whole.
        time.sleep(0.1)
        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        try:
            code = process.wait(timeout=EXIT_TIMEOUT)
        except subprocess.TimeoutExpired:
            return f"still running {EXIT_TIMEOUT:.0f} s after WM_CLOSE"
        if code != 0:
            return f"exit code {code}"
        return read_trace()
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()


def check(stages):
    """What is wrong with one run's stages, or None."""
    missing = [s for s in REQUIRED if s not in stages]
    if missing:
        return f"missing {missing}"
    early = [s for s in AFTER_FIRST_FRAME if s in stages and stages[s] < stages["first_frame"]]
    if early:
        return f"before the first frame: {early}"
    return None


def prepare(env):
    """The one- and three-container workspaces, as (name, {file: bytes})."""
    forget_workspace(LOCAL)
    stages = launch(env)
    if isinstance(stages, str):
        raise RuntimeError(f"saving a new keyboard: {stages}")
    files = {n: (app_dir() / n).read_bytes() for n in ("workspace.mid", "status.json")}
    three = dict(files, **{"workspace.mid": repeated(files["workspace.mid"], 3)})
    return [("1 container", files), ("3 containers", three)]


def place(files):
    app_dir().mkdir(parents=True, exist_ok=True)
    for name, data in files.items():
        (app_dir() / name).write_bytes(data)


def main():
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    LOCAL.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_STARTUP=str(TRACE))
    env.pop("AUDIO_PLUGIN_KEYBOARD_PROBE", None)
    failed = False
    for name, files in prepare(env):
        kept = []
        for run in range(RUNS):
            place(files)
            with BuildLoad() as load:
                stages = launch(env)
            if isinstance(stages, str):
                print(f"FAIL: {name} run {run + 1}: {stages}")
                failed = True
                continue
            problem = check(stages)
            if problem:
                print(f"FAIL: {name} run {run + 1}: {problem}")
                failed = True
            shown = ", ".join(f"{s} {ms:.1f}" for s, ms in sorted(stages.items(), key=lambda x: x[1]))
            busy = f" [build CPU {load.busiest:.0f}%, left out]" if load.busiest > 100 else ""
            print(f"{name} run {run + 1}: {shown}{busy}")
            if load.busiest <= 100:
                kept.append(stages)
        if kept:
            print(f"{name}: median of {len(kept)} runs (ms from main)")
            for stage in REQUIRED[1:] + AFTER_FIRST_FRAME:
                values = [s[stage] for s in kept if stage in s]
                if values:
                    print(f"  {stage:22} {statistics.median(values):8.1f}  ({len(values)} runs)")
                else:
                    print(f"  {stage:22}      not reached")
    print("FAIL" if failed else "PASS")
    return 1 if failed else 0
