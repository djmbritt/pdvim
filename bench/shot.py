#!/usr/bin/env python3
"""shot.py LABEL BINARY DOC KEYS... -> screenshots the test window after the keys (mods:key, e.g. :z :i CTRL:f)."""
import json, os, shutil, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import measure as m
label, binary, doc, keys = sys.argv[1], os.path.abspath(sys.argv[2]), os.path.abspath(sys.argv[3]), sys.argv[4:]
scratch = os.path.join(os.environ["SCRATCH"], f"shot-{label}")
shutil.rmtree(scratch, ignore_errors=True)
for d in ("config", "data", "cache", "state"): os.makedirs(os.path.join(scratch, d))
pidfile = os.path.join(scratch, "pid")
env = (f"XDG_CONFIG_HOME={scratch}/config XDG_DATA_HOME={scratch}/data XDG_CACHE_HOME={os.environ['CACHE']} XDG_STATE_HOME={scratch}/state")
inner = f"echo $$ > {pidfile}; exec env {env} {binary} {doc} >{scratch}/log 2>&1"
subprocess.run(["hyprctl", "dispatch", f'hl.dsp.exec_cmd("sh -c \'{inner}\'", ' '{ float = true, size = "' + os.environ.get("SIZE", "1600 1000") + '", workspace = "1 silent", no_initial_focus = true, opaque = true })'], check=True, capture_output=True)
while not os.path.exists(pidfile) or not open(pidfile).read().strip(): time.sleep(0.01)
pid = int(open(pidfile).read()); found = None
for _ in range(500):
    found = m.window(m.tree(pid))
    if found: break
    time.sleep(0.02)
time.sleep(1.5)
for k in keys:
    mods, key = k.split(":"); m.press(found["address"], mods, key); time.sleep(0.25)
time.sleep(1.5)
found = m.window(m.tree(pid))
mons = json.loads(subprocess.check_output(["hyprctl", "monitors", "-j"]))
ok = any(mm["activeWorkspace"]["id"] == found["workspace"]["id"] for mm in mons)
out = os.path.join(os.environ["SCRATCH"], f"shot-{label}.png")
if ok:
    x, y = found["at"]; w, h = found["size"]
    subprocess.run(["grim", "-g", f"{x},{y} {w}x{h}", out], check=True)
print(json.dumps({"label": label, "visible": ok, "at": found["at"], "size": found["size"], "title": found["title"], "png": out if ok else None}))
for p in reversed(m.tree(pid)):
    try: os.kill(p, 15)
    except OSError: pass
time.sleep(0.6)
