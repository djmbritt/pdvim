#!/usr/bin/env python3
"""drive.py LABEL BINARY DOC -> one JSON line: key-to-sharp times per scenario, CPU, memory."""
import json, os, shutil, subprocess, sys, time, statistics
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import measure as m

SIZE = os.environ.get("SIZE", "2400 1300")
WORKSPACE = os.environ.get("WORKSPACE", "1")

def main(label, binary, doc, scratch):
    shutil.rmtree(scratch, ignore_errors=True)
    for d in ("config", "data", "cache", "state"):
        os.makedirs(os.path.join(scratch, d), exist_ok=True)
    trace = os.path.join(scratch, "trace")
    pidfile = os.path.join(scratch, "pid")
    cache = os.environ.get("CACHE") or f"{scratch}/cache"
    env = (f"XDG_CONFIG_HOME={scratch}/config XDG_DATA_HOME={scratch}/data "
           f"XDG_CACHE_HOME={cache} XDG_STATE_HOME={scratch}/state PDVIM_TRACE={trace}")
    inner = f"echo $$ > {pidfile}; exec env {env} {binary} {doc} >{scratch}/log 2>&1"
    start = time.monotonic()
    subprocess.run(["hyprctl", "dispatch",
                    f'hl.dsp.exec_cmd("sh -c \'{inner}\'", '
                    '{ float = true, size = "' + SIZE + '", workspace = "' + WORKSPACE + ' silent", no_initial_focus = true, opaque = true })'],
                   check=True, capture_output=True)
    while not os.path.exists(pidfile) or not open(pidfile).read().strip():
        time.sleep(0.002)
    pid = int(open(pidfile).read())
    found = None
    while time.monotonic() - start < 20 and not found:
        found = m.window(m.tree(pid)); time.sleep(0.02)
    out = {"label": label, "doc": os.path.basename(doc)}
    if not found:
        out["error"] = "no window"; return out
    time.sleep(2.0)
    found = m.window(m.tree(pid))
    address = found["address"]
    out["size"] = found["size"]; out["title"] = found["title"]
    out["open_cpu_s"] = m.cpu(m.tree(pid)) / m.TICK
    out["open_pss_mb"] = round(m.pss_kb(m.tree(pid)) / 1024)

    def lines():
        try: return open(trace).read().splitlines()
        except OSError: return []

    def scenario(name, keys, gap):
        before_n, before_cpu = len(lines()), m.cpu(m.tree(pid))
        for mods, key in keys:
            m.press(address, mods, key); time.sleep(gap)
        time.sleep(1.5)
        new = lines()[before_n:]
        ms = [float(l.split()[1]) for l in new if l.startswith("sharp")]
        last = new[-1].split() if new else []
        out[name] = {
            "n": len(ms), "median_ms": round(statistics.median(ms), 1) if ms else None,
            "max_ms": round(max(ms), 1) if ms else None,
            "all_ms": [round(x, 1) for x in ms],
            "cpu_s": (m.cpu(m.tree(pid)) - before_cpu) / m.TICK,
            "pss_mb": round(m.pss_kb(m.tree(pid)) / 1024),
            "kept": {"pictures": int(last[3]), "mb": round(int(last[5]) / 1e6, 1)} if len(last) >= 6 else None,
        }

    scenario("turn", [("CTRL", "f")] * 12, 0.3)
    scenario("jump", [("SHIFT", "g"), ("", "g"), ("", "g")] * 4, 0.35)
    scenario("zoom", [("", "z"), ("", "i")] * 8, 0.35)
    scenario("turn_zoomed", [("CTRL", "f")] * 12, 0.5)
    scenario("scroll_zoomed", [("", "j")] * 30, 0.1)
    out["end_title"] = (m.window(m.tree(pid)) or {}).get("title")
    for p in reversed(m.tree(pid)):
        try: os.kill(p, 15)
        except OSError: pass
    time.sleep(0.5)
    for p in m.tree(pid):
        try: os.kill(p, 9)
        except OSError: pass
    return out

if __name__ == "__main__":
    label, binary, doc = sys.argv[1], os.path.abspath(sys.argv[2]), os.path.abspath(sys.argv[3])
    base = os.environ["SCRATCH"]
    print(json.dumps(main(label, binary, doc, os.path.join(base, f"drive-{label}-{os.path.basename(doc)}"))), flush=True)
