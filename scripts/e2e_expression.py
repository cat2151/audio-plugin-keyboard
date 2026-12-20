"""The `--expression` step of e2e_keys.py: velocity, modulation and help by their keys.

Checks, with the keyboard window in front, from the UMP words the probe file shows for lane 0:
the default sweep sends CC1 0 once and holds it while nothing is recorded; Ctrl+Shift+W
(modulation 127) sends CC1 127 once; Ctrl+V (velocity 100) makes `z` a Note On of velocity
100; F1 opens the help window without taking the focus from the keyboard, and it closes again.
A screenshot of the help goes to target/e2e/keys/help.png.
Then Ctrl+W (sweep) and Space: holding `z` sends CC1 of more than one value. Esc, and the
Simple view from the palette: holding `z` sends no CC1. The Full view comes back last.
"""

import time

from e2e_companions import VK_CONTROL, shoot
from e2e_launch import WM_CLOSE, find, user32, wait_for

HELP = "ヘルプ"
VK_SHIFT = 0x10
SCAN_W = 0x11
SCAN_V = 0x2F
SCAN_F1 = 0x3B
SCAN_SPACE = 0x39
SCAN_ESC = 0x01
IDLE = 2.5
SETTLE = 1.0
HOLD_Z = 1.0
CC1 = 0x20B00100
NOTE_ON_C4_100 = 0x20903C64


def cc1_values(probe):
    return [w & 0x7F for _, lane, w in probe.words if lane == 0 and w & 0xFFFFFF00 == CC1]


def check(pid, keyboard, probe, scan_z, send, key_input, scancode, keyup):
    """Returns an error message or None."""

    def tap(scan, modifiers=()):
        down = [key_input(vk=vk) for vk in modifiers]
        up = [key_input(vk=vk, flags=keyup) for vk in reversed(modifiers)]
        send(
            *down,
            key_input(scan=scan, flags=scancode),
            key_input(scan=scan, flags=scancode | keyup),
            *up,
        )

    def settle(seconds):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            probe.lines()
            time.sleep(0.02)

    if not wait_for(lambda: probe.lines() is not None and cc1_values(probe)):
        return "no CC1 word for the default sweep"
    settle(IDLE)
    if cc1_values(probe) != [0]:
        return f"the idle sweep sent CC1 {cc1_values(probe)}, not 0 once"
    print(f"idle sweep: CC1 {cc1_values(probe)} over {IDLE} s")
    tap(SCAN_W, (VK_CONTROL, VK_SHIFT))
    settle(SETTLE)
    if cc1_values(probe) != [0, 127]:
        return f"Ctrl+Shift+W sent CC1 {cc1_values(probe)[1:]}, not 127 once"
    print(f"Ctrl+Shift+W: CC1 {cc1_values(probe)[1:]}")
    tap(SCAN_V, (VK_CONTROL,))
    time.sleep(0.2)
    tap(scan_z)
    settle(SETTLE)
    notes = [w for _, lane, w in probe.words if lane == 0 and w & 0xFFF00000 == 0x20900000]
    if NOTE_ON_C4_100 not in notes:
        return f"Ctrl+V then z played {[f'{w:08x}' for w in notes]}, not {NOTE_ON_C4_100:08x}"
    print(f"Ctrl+V then z: {[f'{w:08x}' for w in notes]}")
    tap(SCAN_F1)
    if not wait_for(lambda: find(pid, HELP)):
        return "F1 did not open the help window"
    hwnd = find(pid, HELP)
    time.sleep(0.3)
    if user32.GetForegroundWindow() != keyboard:
        return "the help window took the focus from the keyboard window"
    print(f"screenshot: {shoot(hwnd, 'help')}")
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
    if not wait_for(lambda: find(pid, HELP) is None):
        return "the help window did not close"
    return simple_sends_no_cc1(probe, scan_z, tap, settle, send, key_input, scancode, keyup)


def held_cc1(probe, scan_z, settle, send, key_input, scancode, keyup):
    """The CC1 values the probe shows while `z` is held for HOLD_Z seconds."""
    settle(SETTLE)
    before = len(cc1_values(probe))
    send(key_input(scan=scan_z, flags=scancode))
    settle(HOLD_Z)
    send(key_input(scan=scan_z, flags=scancode | keyup))
    return cc1_values(probe)[before:]


def simple_sends_no_cc1(probe, scan_z, tap, settle, *keys):
    """From modulation 127: Ctrl+W (sweep), Space, `z` held sends a rising CC1; Esc. Simple from
    the palette, `z` held sends no CC1. Back to Full from the palette. Returns an error or None."""
    import e2e_palette

    tap(SCAN_W, (VK_CONTROL,))
    tap(SCAN_SPACE)
    swept = held_cc1(probe, scan_z, settle, *keys)
    tap(SCAN_ESC)
    if len(set(swept)) < 2:
        return f"Full with the sweep recording sent CC1 {swept} while z was held"
    print(f"Full, sweep, Space, z held: CC1 {swept[0]}..{swept[-1]} ({len(swept)} words)")
    settle(SETTLE)
    e2e_palette.run("simple")
    simple = held_cc1(probe, scan_z, settle, *keys)
    if simple:
        return f"Simple sent CC1 {simple} while z was held"
    print("Simple, z held: no CC1")
    e2e_palette.run("full")
    settle(SETTLE)
    return None
