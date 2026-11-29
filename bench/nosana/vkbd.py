"""One virtual keyboard, kept for the whole session, so that the windows get
its keymap once, as from a real keyboard. Reads "MODS KEY" lines from a fifo."""
import os, subprocess, sys, tempfile, time
sys.path.insert(0, "/root")
from pywayland.client import Display
from proto.wayland import WlSeat
from proto.virtual_keyboard_unstable_v1 import ZwpVirtualKeyboardManagerV1

CODES = {"j": 36, "k": 37, "f": 33, "g": 34, "q": 16, "y": 21, "semicolon": 39, "Return": 28}
MODS = {"-": (0, None), "SHIFT": (1, 42), "CTRL": (4, 29)}

display = Display()
display.connect()
found = {}

def on_global(registry, name, interface, version):
    if interface == "wl_seat":
        found["seat"] = registry.bind(name, WlSeat, 5)
    elif interface == "zwp_virtual_keyboard_manager_v1":
        found["manager"] = registry.bind(name, ZwpVirtualKeyboardManagerV1, 1)

registry = display.get_registry()
registry.dispatcher["global"] = on_global
display.roundtrip()
keyboard = found["manager"].create_virtual_keyboard(found["seat"])
keymap = subprocess.check_output(["xkbcli", "compile-keymap", "--layout", "us"]) + b"\0"
f = tempfile.TemporaryFile()
f.write(keymap)
f.flush()
keyboard.keymap(1, f.fileno(), len(keymap))
display.roundtrip()

def now():
    return int(time.monotonic() * 1000) & 0xFFFFFFFF

fifo = "/run/user/0/keys"
if not os.path.exists(fifo):
    os.mkfifo(fifo)
hold = os.open(fifo, os.O_RDWR)
with os.fdopen(hold, "r", buffering=1) as lines:
    for line in lines:
        mods, key = line.split()
        mask, modkey = MODS[mods]
        if modkey:
            keyboard.key(now(), modkey, 1)
            keyboard.modifiers(mask, 0, 0, 0)
        keyboard.key(now(), CODES[key], 1)
        keyboard.key(now(), CODES[key], 0)
        if modkey:
            keyboard.key(now(), modkey, 0)
            keyboard.modifiers(0, 0, 0, 0)
        display.roundtrip()
