"""The `--resident` step of e2e_keys.py: Ctrl+T starts cat-plugin-player and shows its browser.

Checks, with the keyboard window in front: Ctrl+T starts the player (a child process of the
keyboard) and a window of it becomes visible; Down in the browser chooses another patch, which
the keyboard plays and answers with `Applied(Ok)` (read from the player's resident log under the
TEMP that e2e_keys.py gives the keyboard and so the player; skipped when the player's log says
its patch catalog is unavailable); Esc on that window hides the browser and the keyboard window
is the foreground window again. A screenshot of the player after the choice goes to
target/e2e/keys/player.png. After the keyboard has exited, `wait_gone` checks that the player
ended with it (the closed pipes end it).
The player finds its data through the known folder, not LOCALAPPDATA, so it runs on the author's
own cat-plugin-player data and refreshes the downloaded files in its `patch-catalog` there.
The step is skipped when the sibling repo's release build of the player is missing.
"""

import ctypes
import ctypes.wintypes as wintypes
import time

from e2e_companions import VK_CONTROL, shoot, wait_for
from e2e_launch import ROOT, user32, windows

TEMP = ROOT / "target" / "e2e" / "keys" / "temp"
LOG = TEMP / "cat-resident-log" / "player.log"
PLAYER = ROOT.parent / "cat-plugin-player" / "target" / "release" / "cat-plugin-player.exe"
SCAN_T = 0x14
SCAN_ESCAPE = 0x01
SCAN_DOWN = 0x50
KEYEVENTF_EXTENDEDKEY = 0x0001
# The catalog may still be loading when the browser shows.
ANSWER = 60.0
# A first start in a fresh LOCALAPPDATA may scan the installed plugins first.
SHOW = 60.0
GONE = 10.0
TH32CS_SNAPPROCESS = 0x2
SYNCHRONIZE = 0x00100000
PROCESS_TERMINATE = 0x0001

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
kernel32.OpenProcess.restype = wintypes.HANDLE


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wintypes.DWORD),
        ("cntUsage", wintypes.DWORD),
        ("th32ProcessID", wintypes.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t),
        ("th32ModuleID", wintypes.DWORD),
        ("cntThreads", wintypes.DWORD),
        ("th32ParentProcessID", wintypes.DWORD),
        ("pcPriClassBase", ctypes.c_long),
        ("dwFlags", wintypes.DWORD),
        ("szExeFile", ctypes.c_wchar * 260),
    ]


def children(pid, name):
    """Process ids of the children of `pid` running `name`."""
    snapshot = kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    entry = PROCESSENTRY32W(dwSize=ctypes.sizeof(PROCESSENTRY32W))
    found = []
    try:
        more = kernel32.Process32FirstW(snapshot, ctypes.byref(entry))
        while more:
            if entry.th32ParentProcessID == pid and entry.szExeFile.lower() == name:
                found.append(entry.th32ProcessID)
            more = kernel32.Process32NextW(snapshot, ctypes.byref(entry))
    finally:
        kernel32.CloseHandle(snapshot)
    return found


def log_lines():
    try:
        return LOG.read_text(encoding="utf-8", errors="replace").splitlines()
    except FileNotFoundError:
        return []


def choose(send, key_input, scancode, keyup):
    """Moves the browser's cursor until the player reports the keyboard's answer."""
    down = scancode | KEYEVENTF_EXTENDEDKEY
    started = time.monotonic()
    answers = lambda: [l for l in log_lines() if " answer for " in l]
    unavailable = lambda: [l for l in log_lines() if 'status="Patch catalog unavailable' in l]
    while not answers() and time.monotonic() - started < ANSWER:
        if unavailable():
            status = unavailable()[-1].split('status="', 1)[1].rstrip('"')
            print(f"resident: choosing SKIPPED, the player says: {status}")
            return None
        send(key_input(scan=SCAN_DOWN, flags=down), key_input(scan=SCAN_DOWN, flags=down | keyup))
        wait_for(answers, 2.0)
    if not answers():
        return f"Down in the browser got no answer within {ANSWER:.0f} s (see {LOG})"
    answer = answers()[0].split(" ", 2)[2]
    print(f"resident: {answer} ({time.monotonic() - started:.1f} s after the first Down)")
    if not answer.endswith(": Ok(())"):
        return f"the keyboard did not play the chosen patch: {answer}"
    return None


def check(pid, keyboard, bring_to_front, send, key_input, scancode, keyup):
    """Returns (error or None, the player's process id or None)."""
    if not PLAYER.is_file():
        print(f"resident: SKIP, {PLAYER.name} is not built in the sibling repo")
        return None, None
    if not bring_to_front(keyboard):
        return "the keyboard window did not come to the front", None
    send(
        key_input(vk=VK_CONTROL),
        key_input(scan=SCAN_T, flags=scancode),
        key_input(scan=SCAN_T, flags=scancode | keyup),
        key_input(vk=VK_CONTROL, flags=keyup),
    )
    started = time.monotonic()
    if not wait_for(lambda: children(pid, PLAYER.name), 10.0):
        return "Ctrl+T started no cat-plugin-player", None
    player = children(pid, PLAYER.name)[0]
    if not wait_for(lambda: [w for w in windows(player) if w[1]], SHOW):
        return f"no window of the player showed within {SHOW:.0f} s", player
    hwnd, title = next(w for w in windows(player) if w[1])
    print(f"resident: '{title}' showed {time.monotonic() - started:.1f} s after Ctrl+T")
    if not bring_to_front(hwnd):
        return "the player window did not come to the front", player
    error = choose(send, key_input, scancode, keyup)
    # After the choice: a window just shown is still blank.
    print(f"screenshot: {shoot(hwnd, 'player')}")
    if error:
        return error, player
    send(key_input(scan=SCAN_ESCAPE, flags=scancode), key_input(scan=SCAN_ESCAPE, flags=scancode | keyup))
    if not wait_for(lambda: user32.GetForegroundWindow() == keyboard):
        return "after Esc on the browser, the keyboard window did not get the focus back", player
    print("resident: Esc hid the browser and the keyboard window is in front again")
    return None, player


def wait_gone(player):
    """Returns an error message or None; a player left running is killed."""
    handle = kernel32.OpenProcess(SYNCHRONIZE | PROCESS_TERMINATE, False, player)
    if not handle:
        return None
    try:
        if kernel32.WaitForSingleObject(handle, int(GONE * 1000)) == 0:
            print("resident: the player ended with the keyboard")
            return None
        kernel32.TerminateProcess(handle, 1)
        return f"the player was still running {GONE:.0f} s after the keyboard exited"
    finally:
        kernel32.CloseHandle(handle)
