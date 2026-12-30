#!/usr/bin/env python3
"""How fast the app is on this computer, and whether it rests: linux/measure.py target/release/denkink
Without a screen it makes one in memory. The same as windows/measure.ps1."""
import csv, os, subprocess, sys, time

exe = os.path.abspath(sys.argv[1])
os.makedirs("target/measured", exist_ok=True)
screen = None
if not os.environ.get("DISPLAY") and not os.environ.get("WAYLAND_DISPLAY"):
    os.environ["DISPLAY"] = ":94"
    screen = subprocess.Popen(["Xvfb", ":94", "-screen", "0", "1440x900x24"], stderr=subprocess.DEVNULL)
    time.sleep(2)


def part(values, share):
    values = sorted(values)
    return values[int((len(values) - 1) * share)] if values else float("nan")


def run(name, args, seconds):
    log = f"target/measured/{name}.csv"
    if os.path.exists(log):
        os.remove(log)
    try:
        p = subprocess.run([exe, "--try", *args, "--log", log, "--check"], capture_output=True, text=True, timeout=seconds)
        for line in (p.stdout + p.stderr).splitlines():
            if line.startswith("check") or "rror" in line or "panick" in line:
                print(line)
    except subprocess.TimeoutExpired:
        print(f"{name}: no end after {seconds} s")
    if not os.path.exists(log):
        return print(f"{name}: nothing was measured")
    rows = list(csv.DictReader(open(log)))[60:]
    cpu, total, start = ([float(r[k]) for r in rows if r.get(k)] for k in ("cpu_ms", "total_ms", "start_ms"))
    steps = [b - a for a, b in zip(start, start[1:])]
    print(f"{name}: {len(rows)} frames, processor {part(cpu, .5):.2f} ms, slowest of a hundred {part(cpu, .99):.2f}, "
          f"next frame after {part(steps, .5):.1f}, finished after {part(total, .5):.1f}", flush=True)


def used(pid):
    about = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    pages = int(open(f"/proc/{pid}/statm").read().split()[1])
    return (int(about[11]) + int(about[12])) * 1000 // os.sysconf("SC_CLK_TCK"), pages * os.sysconf("SC_PAGE_SIZE") >> 20


try:
    print(" ".join(os.uname()[i] for i in (0, 2, 4)))
    run("handwriting", ["--replay", "traces/handwriting.csv"], 120)
    for s in ("pan", "zoom", "append"):
        run(s, ["--strokes", "100000", "--run", s, "--frames", "200"], 240)
    p = subprocess.Popen([exe, "--try", "--strokes", "20000"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(30)
    if p.poll() is not None:
        sys.exit("resting: it has ended by itself")
    before = used(p.pid)[0]
    time.sleep(10)
    after, mb = used(p.pid)
    print(f"resting: {after - before} ms of the processor in 10 s, {mb} MB")
    p.kill()
finally:
    if screen:
        screen.kill()
