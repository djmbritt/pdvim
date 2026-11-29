#!/usr/bin/env python3
"""What each build asks of the GPU: samples nvidia-smi every 100 ms while
the compositor sits alone (base), with the document open and idle, while
`j` is pressed 60 times a second, and while `Ctrl-f` is pressed 10 times a
second. One JSON line a run. GPU memory, utilisation and power are of the
whole card, so each build's share is the difference from base.

    gpu.py LABEL BINARY DOC
"""
import json, os, shutil, statistics, subprocess, sys, threading, time

sys.path.insert(0, "/root/gpui/experiments/bench")
import measure  # noqa: E402

samples = []


def sample():
    p = subprocess.Popen(["nvidia-smi", "--query-gpu=memory.used,utilization.gpu,power.draw,clocks.sm",
                          "--format=csv,noheader,nounits", "-lms", "100"], stdout=subprocess.PIPE, text=True)
    for line in p.stdout:
        try:
            samples.append((time.monotonic(), *[float(x) for x in line.split(",")]))
        except ValueError:
            pass


def phase(start, end):
    rows = [s for s in samples if start <= s[0] <= end]
    if not rows:
        return None
    return {"mem_mib": statistics.median(r[1] for r in rows),
            "util_pct": round(statistics.mean(r[2] for r in rows), 2),
            "power_w": round(statistics.mean(r[3] for r in rows), 2),
            "sm_mhz": round(statistics.mean(r[4] for r in rows)),
            "samples": len(rows)}


def gpu_use(pids):
    """Which GPU libraries and devices the process holds."""
    libs, devices = set(), set()
    for p in pids:
        try:
            for line in open(f"/proc/{p}/maps"):
                name = line.split()[-1].rsplit("/", 1)[-1]
                if any(k in name for k in ("nvidia", "vulkan", "lvp", "llvm", "gallium")):
                    libs.add(name.split(".so")[0])
            for fd in os.listdir(f"/proc/{p}/fd"):
                target = os.readlink(f"/proc/{p}/fd/{fd}")
                if target.startswith(("/dev/nvidia", "/dev/dri")):
                    devices.add(target)
        except OSError:
            pass
    return sorted(libs), sorted(devices)


def steady(pid, address, mods, key, rate, seconds):
    before, began = measure.cpu(measure.tree(pid)), time.monotonic()
    n = 0
    while time.monotonic() - began < seconds:
        measure.press(address, mods, key)
        n += 1
        wait = began + n / rate - time.monotonic()
        if wait > 0:
            time.sleep(wait)
    end = time.monotonic()
    out = phase(began + 0.5, end) or {}
    out["presses"] = n
    out["cpu_s"] = (measure.cpu(measure.tree(pid)) - before) / measure.TICK
    return out


def main(label, binary, doc):
    scratch = f"/root/scratch/gpu-{label}"
    shutil.rmtree(scratch, ignore_errors=True)
    for d in ("config", "data", "state"):
        os.makedirs(f"{scratch}/{d}")
    cache = os.environ["CACHE"]
    os.makedirs(cache, exist_ok=True)
    threading.Thread(target=sample, daemon=True).start()
    t0 = time.monotonic()
    time.sleep(3)
    result = {"label": label, "doc": os.path.basename(doc), "base": phase(t0 + 1, time.monotonic())}
    pidfile = f"{scratch}/pid"
    env = (f"XDG_CONFIG_HOME={scratch}/config XDG_DATA_HOME={scratch}/data "
           f"XDG_CACHE_HOME={cache} XDG_STATE_HOME={scratch}/state")
    inner = f"echo $$ > {pidfile}; exec env {env} {binary} {doc} >{scratch}/log 2>&1"
    subprocess.run(["hyprctl", "dispatch", f'hl.dsp.exec_cmd("sh -c \'{inner}\'", {{ float = true }})'], check=True)
    while not os.path.exists(pidfile) or not open(pidfile).read().strip():
        time.sleep(0.002)
    pid = int(open(pidfile).read())
    found = None
    while found is None:
        time.sleep(0.05)
        found = measure.window(measure.tree(pid))
    address = found["address"]
    time.sleep(3)
    result["libs"], result["devices"] = gpu_use(measure.tree(pid))
    result["procs"] = subprocess.run("nvidia-smi | sed -n '/Processes:/,$p'", shell=True,
                                     capture_output=True, text=True).stdout.splitlines()[4:-1]
    before, began = measure.cpu(measure.tree(pid)), time.monotonic()
    time.sleep(8)
    result["idle"] = phase(began, time.monotonic())
    result["idle"]["cpu_s"] = (measure.cpu(measure.tree(pid)) - before) / measure.TICK
    result["scroll"] = steady(pid, address, "", "j", 60, 10)
    time.sleep(1)
    result["page"] = steady(pid, address, "CTRL", "f", 10, 8)
    result["end_title"] = (measure.window(measure.tree(pid)) or {}).get("title")
    for p in reversed(measure.tree(pid)):
        try:
            os.kill(p, 9)
        except OSError:
            pass
    time.sleep(1)
    print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
