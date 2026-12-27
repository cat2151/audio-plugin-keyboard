"""A shot of the Simple view naming a random patch, for a look (target/e2e/simple-view.png).

The exe runs with LOCALAPPDATA under target/e2e/simple-view (kept between runs, see
e2e_launch.py) as a new keyboard, so it opens in the Simple view. Needs PIL and cmrt's patch
catalog (see e2e_random.py). F2 goes in once the app has settled (see e2e_keys.py).
1. The window shows an LED (its dark back) with lit text: `Surge XT / Init Saw`.
2. F2 plays a random patch: its plugin is saved in workspace.mid within 30 s.
3. The LED's lit text has changed, and the window is saved to target/e2e/simple-view.png.
The strings on the LED, the piano's LED and the mode are checked in the headless tests
(`keyboard::tests::naming`); this only shows that the real window draws and updates the LED.
"""

import ctypes
import os
import subprocess
import sys
import time

import e2e_palette
import e2e_random
from e2e_companions import rect
from e2e_keys import (
    KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE,
    bring_to_front,
    key_input,
    send,
    wait_settled,
)
from e2e_launch import (
    EXE,
    ROOT,
    TITLE,
    forget_workspace,
    unreached,
    user32,
    wait_for,
    wait_window,
)

LOCAL = ROOT / "target" / "e2e" / "simple-view" / "local"
PROBE = ROOT / "target" / "e2e" / "simple-view" / "probe.txt"
SHOT = ROOT / "target" / "e2e" / "simple-view.png"
LED_BACK = (0x1A, 0x06, 0x04)
# The first frames, and the repaint after a patch is saved.
SETTLE = 1.5
# Lit text: far redder than the LED's back or any gray.
LIT_PIXELS = 50


def lit(pixel):
    r, g, b = pixel[:3]
    return r > 180 and r - g > 100 and r - b > 120


def grab(hwnd):
    from PIL import ImageGrab

    return ImageGrab.grab(bbox=rect(hwnd), all_screens=True).convert("RGB")


def led(image):
    """The LED of the keyboard pane (the topmost one) and its lit pixels, or None."""
    width, height = image.size
    data = image.load()
    for y in range(height):
        xs = [x for x in range(width) if data[x, y] == LED_BACK]
        if len(xs) > 100:
            break
    else:
        return None
    left, right = xs[0], xs[-1]
    bottom = y
    while bottom + 1 < height and data[left + 2, bottom + 1] == LED_BACK:
        bottom += 1
    # The stroke and the corners lie outside the back's fill.
    box = (left, y - 2, right + 1, bottom + 3)
    crop = image.crop(box)
    rgb = crop.tobytes()
    pixels = (rgb[i : i + 3] for i in range(0, len(rgb), 3))
    return box, crop, sum(1 for p in pixels if lit(p))


def run(hwnd):
    """Steps 1 to 3; returns an error or None."""
    error = unreached(LOCAL) or wait_settled(PROBE)
    if error:
        return error
    if not bring_to_front(hwnd):
        return "the keyboard window did not come to the front"
    time.sleep(SETTLE)
    before = led(grab(hwnd))
    if before is None or before[2] < LIT_PIXELS:
        return f"1: no lit LED in the window: {before and before[::2]}"
    print(f"1: LED at {before[0]}, {before[2]} lit pixels")
    if e2e_random.plugin_saved(LOCAL):
        return "workspace.mid names a plugin before F2"
    scan = e2e_random.SCAN_F2
    send(
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE),
        key_input(scan=scan, flags=KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP),
    )
    if not wait_for(lambda: e2e_random.plugin_saved(LOCAL), e2e_random.PATCH_TIMEOUT):
        return f"2: no plugin in workspace.mid {e2e_random.PATCH_TIMEOUT:.0f} s after F2"
    print(f"2: F2 -> {e2e_random.clap_paths(LOCAL)}")
    time.sleep(SETTLE)
    image = grab(hwnd)
    image.save(SHOT)
    after = led(image)
    if after is None or after[2] < LIT_PIXELS:
        return f"3: no lit LED after F2: {after and after[::2]}"
    if after[1].tobytes() == before[1].tobytes():
        return "3: the LED shows the same text after F2"
    print(f"3: LED text changed ({after[2]} lit pixels); screenshot {SHOT}")
    return None


def main():
    if not EXE.is_file():
        print(f"FAIL: {EXE} is missing; run cargo build --release")
        return 1
    try:
        import PIL  # noqa: F401
    except ImportError:
        print("FAIL: PIL is not installed")
        return 1
    # Physical pixels, as GetWindowRect gives and ImageGrab takes.
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    LOCAL.mkdir(parents=True, exist_ok=True)
    forget_workspace(LOCAL)
    PROBE.unlink(missing_ok=True)
    env = dict(os.environ, LOCALAPPDATA=str(LOCAL), AUDIO_PLUGIN_KEYBOARD_PROBE=str(PROBE))
    process = subprocess.Popen([str(EXE), "--lang", "ja"], env=env)
    try:
        hwnd = wait_window(process)
        if hwnd is None:
            print(f"FAIL: no '{TITLE}' window (exit code {process.poll()})")
            return 1
        error = run(hwnd) or e2e_palette.close(process, hwnd)
        if error:
            print(f"FAIL: {error}")
            return 1
        print("PASS")
        return 0
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()


if __name__ == "__main__":
    sys.exit(main())
