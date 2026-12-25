"""Offline replay of the reference free-eye tick with the Chase Cam swing.
usage: chase-cam-follow-law-implement-d433-w16-20261225.py [--json OUT]
Inputs per frame: the recorded look point, player position and body heading of a stored trace.
The eye runs free: it is seeded once (and again on each camera-key frame) and never corrected."""
import json, math, sys
ROOT = "/Volumes/Kuluu/src/kuluu/artifacts/"
NEW, OLD = ROOT + "implement-d433-w11/ref-%s.json", ROOT + "vxne.7-ref-c7a1/%s.json"
TICKS = 2
def wrap(a): return (a + math.pi) % (2 * math.pi) - math.pi
def yaw(eye, look): return math.atan2(-(look[2] - eye[2]), look[0] - eye[0])
def load(path):
    d = json.load(open(path)); s = d["samples"]
    cam = set()
    down = {}
    for f, k, on in d["schedule"]:
        if k in ("left", "right", "up", "down"):
            if on: down[k] = f
            else: cam.update(range(down.pop(k), f + 2))
    return s, cam
def tick(eye, look, body, st, p):
    """One 60 Hz tick. st: gate counter, gate position, height holdoff."""
    to = [l - e for l, e in zip(look, eye)]
    reach = math.sqrt(sum(v * v for v in to))
    if p["gate"] and st["n"] > 0:
        if math.hypot(st["pos"][0] - st["at"][0], st["pos"][1] - st["at"][1]) > 0.5: st["n"] -= 1
    if st["n"] <= 0 or not p["gate"]:
        bx, bz = -math.cos(body), math.sin(body)
        ox, oz = eye[0] - look[0], eye[2] - look[2]
        dot = (bx * ox + bz * oz) / math.hypot(ox, oz)
        if -0.5 < dot < 0.99:
            if p["law"] == "angular":
                rel = math.atan2(bx * oz - bz * ox, dot * math.hypot(ox, oz)); r = -rel * p["k"]
                c, s = math.cos(r), math.sin(r)
                eye = [look[0] + ox * c - oz * s, eye[1], look[2] + ox * s + oz * c]
            else:
                eye = [eye[0] + p["k"] * (look[0] + bx * reach - eye[0]), eye[1], eye[2] + p["k"] * (look[2] + bz * reach - eye[2])]
    if p["band"]:
        if reach > 6: eye = [e + v * (reach - 6) * 0.012 for e, v in zip(eye, to)]
        if reach < 3:
            eye = [e - v * (3 - reach) * 0.125 for e, v in zip(eye, to)]; st["hold"] = 10
        ox, oz = eye[0] - look[0], eye[2] - look[2]; h = math.hypot(ox, oz)
        if h < 3:
            q = (3 - h) * 0.125 / h; eye = [eye[0] + ox * q, eye[1], eye[2] + oz * q]; st["hold"] = 10
    return eye
def replay(s, cam, **over):
    p = dict(k=0.025, law="chord", band=True, gate=True, lag=0, lead=True); p.update(over)
    eye = list(s[0]["eye"]); st = dict(n=0, pos=(0, 0), at=(0, 0), hold=0, gap=abs(eye[1] - s[0]["look"][1]))
    out = []; lead = [s[0]["px"], s[0]["pz"]]; focus = [s[0]["look"][0], s[0]["look"][2]]; st["focus_err"] = 0
    for i, r in enumerate(s):
        # The gate measures the first follow stage, which keeps 0.875 of its gap a tick. The second
        # stage, which keeps 0.75, only checks that stage against the recorded look point.
        for _ in range(TICKS if i else 0):
            lead = [a + (b - a) * 0.125 for a, b in zip(lead, (r["px"], r["pz"]))]
        for _ in range(TICKS if i else 0):
            focus = [a + (b - a) * 0.25 for a, b in zip(focus, lead)]
        st["focus_err"] = max(st["focus_err"], math.dist(focus, (r["look"][0], r["look"][2])))
        st["at"] = tuple(lead) if p["lead"] else (r["px"], r["pz"]); look = r["look"]
        if i == 0 or i in cam:
            eye = list(r["eye"]); st["gap"] = abs(eye[1] - look[1])
            if i in cam: st["n"] = 4; st["pos"] = st["at"]
            out.append(None); continue
        st["hold"] = max(0, st["hold"] - TICKS)
        for _ in range(TICKS): eye = tick(eye, look, s[max(0, i - p["lag"])]["heading"], st, p)
        if st["hold"] == 0 and eye[1] < look[1] and look[1] - eye[1] < st["gap"]: eye[1] = look[1] - st["gap"]
        st["gap"] = abs(eye[1] - look[1])
        out.append(list(eye))
    replay.focus_err = st["focus_err"]
    return out
def score(s, out):
    e = [wrap(yaw(o, r["look"]) - r["cam_yaw"]) for o, r in zip(out, s) if o]
    d = [math.hypot(o[0] - r["look"][0], o[2] - r["look"][2]) - math.hypot(r["eye"][0] - r["look"][0], r["eye"][2] - r["look"][2]) for o, r in zip(out, s) if o]
    rms = lambda v: math.sqrt(sum(x * x for x in v) / len(v))
    return dict(yaw_max=round(max(map(abs, e)), 4), yaw_rms=round(rms(e), 4), yaw_final=round(e[-1], 4), dist_max=round(max(map(abs, d)), 3), frames=len(e))
RUNS = {f"back-{i}": NEW % f"back-{i}" for i in (1, 2, 3)}
RUNS.update({f"offwalk-{i}": NEW % f"offwalk-{i}" for i in (1, 2, 3, 4)})
for pre in ("chase-", "fchase-"):
    for n in ("back", "offwalk", "sidestep", "diagfwd", "diagback", "walk", "walkturn", "walkcam", "pulse6", "pulse15", "offstand"):
        RUNS[pre + n] = OLD % (pre + n)
VARIANTS = {"law": {}, "previous_yaw": dict(lag=1), "no_gate": dict(gate=False), "gate_on_body": dict(lead=False), "no_band": dict(band=False), "angular_k": dict(law="angular", k=0.0274)}
def main():
    T = {n: load(f) for n, f in RUNS.items()}
    sse = lambda k: sum(score(*(lambda s, c: (s, replay(s, c, k=k)))(*T[f"back-{i}"]))["yaw_rms"] ** 2 for i in (1, 2, 3))
    ks = [round(0.0200 + 0.0001 * i, 4) for i in range(101)]; best = min(ks, key=sse)
    print("fitted k per tick on back-1..3:", best)
    table = {n: {v: score(s, replay(s, c, **o)) for v, o in VARIANTS.items()} for n, (s, c) in T.items()}
    print(f"{'run':17}" + "".join(f"{v:>22}" for v in VARIANTS) + "   dist_max")
    for n, r in table.items(): print(f"{n:17}" + "".join(f"{r[v]['yaw_max']:>13.4f} {r[v]['yaw_rms']:.4f} " .rjust(22) for v in VARIANTS), r["law"]["dist_max"], r["law"]["frames"])
    fe = {}
    for n, (s, c) in T.items(): replay(s, c); fe[n] = round(replay.focus_err, 4)
    print("recorded look point against the two follow stages, max yalm:", max(fe.values()), fe)
    if "--json" in sys.argv: json.dump(dict(fitted_k_per_tick=best, table=table), open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=1)
if __name__ == "__main__": main()
