# Run sheet: second quiet-host span, seven timing trials

Author: implement-d433-w60, 2026-12-25. File-only. Nothing here was run: no client, server, lease, lock or build.
Script names and flags were checked against `--help` or source. `unchecked:` marks what was not.
Run it after the paired reel video (kuluu-next-k6rwp.2) ends. One paired worker, Mac mini, one client pair at a time.

Placeholders: `<A>` actor, `<EXE>` and `<REV>` the Kuluu build, `<SOCK>` agent socket, `<KD>` key-drive port,
`<RP>` reference control port, `<KPID>` `<RPID>` client PIDs, `<N>` local slot, `<AUTH,DATA,VIEW,SEARCH>` slot ports,
`<CRED>` `/Volumes/Kuluu/src/kuluu/reference/xi-on-anything/build/milestone-evidence`,
`<MAIN>` `/Volumes/Kuluu/src/kuluu` (the `artifacts/` paths below are there, on the Mac mini only).

Build: main at `d58be4bf0` or the next build of main. `d58be4bf0` holds the 0x76 turn hold (808ae85fc), the
Chase Cam law (9ef98a462), `ROW_STEP_SECS = 8/30` and the o1jr 0x00B log line. No trial here builds it.

Run every command from the worker worktree. Prefix each `bd`, lease, host_capacity, run-client, run-reference,
cargo and server command with `BEADS_ACTOR=<A>`.

## Order

| # | Trial | Server | Accounts | Launches |
| --- | --- | --- | --- | --- |
| A1 | yxn4.24 event 758 pauses, with yxn4.23 framing | shared | sv5ref1114, sv5nat1114 | one pair |
| A2 | o1jr Mog House fade | shared | svref1111, svnat1111 | 3 reference, then 3 Kuluu |
| A3 | vxne.13 chat slide | shared | svnat1111 | reuses the last A2 Kuluu |
| A4 | vxne.18 right drag | shared | svnat1111 | same Kuluu |
| B1 | dwfc.2.16 fishing endings, with yxn4.136 resends | local, `--why transport` | copies of sv4 pair | one pair |
| B2 | yxn4.11 ferry departure | same local slot | same | same pair |

B1 fills the wait for the ferry. A3 and A4 need no reference launch: their reference halves are stored.

## Preflight and cleanup

Use the sections "Preconditions (before each group)" and "Cleanup (every group)" of
`docs/reel-quiet-window-runsheet-implement-d433-w20-20261225.md`, with two changes:

- Quiet hold: `--ttl 60m`. Renew it before it ends. Record `uptime` load with each measured run.
- Release `zone:` nothing: no trial here changes a zone for other players.

Also from that sheet: "Common steps" > "Launch" and "Match". Every launch here passes `--timing`.
`PD` below means `python3 scripts/pair_drive.py --ref-port <RP> --agent <SOCK> --key-drive <KD>`.
It is shorthand, not a shell variable.

Leases (acquire alone; on `held by`, stop):

```sh
BEADS_ACTOR=<A> python3 scripts/lease.py acquire --account sv5ref1114 --ttl 30m --note kuluu-next-yxn4.24
BEADS_ACTOR=<A> python3 scripts/lease.py acquire --account sv5nat1114 --ttl 30m --note kuluu-next-yxn4.24
BEADS_ACTOR=<A> python3 scripts/lease.py acquire --account svref1111 --ttl 30m --note kuluu-next-o1jr
BEADS_ACTOR=<A> python3 scripts/lease.py acquire --account svnat1111 --ttl 30m --note kuluu-next-o1jr
```

### Shared-server dump and restore (A1, A2)

Before the first login, and again after the last logout, dump the characters. Reuse the two helper files of
implement-d433-w33. In the copy of `restore.py`, point `sys.path` at your worktree.

```sh
mkdir -p build/<A> && cp <MAIN>/artifacts/implement-d433-w33/{dump.sh,restore.py} build/<A>/
sh build/<A>/dump.sh build/<A>/before.sql 9,10,17,18
# after the trial, with every client logged out:
sh build/<A>/dump.sh build/<A>/after.sql 9,10,17,18
python3 build/<A>/restore.py build/<A>/before.sql build/<A>/after.sql <CHARID> <ACCID> > build/<A>/restore-<CHARID>.sql
docker --context xi-trial exec -i xi-trial-database-1 sh -c 'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" xidb' \
  < build/<A>/restore-<CHARID>.sql
```

charid/accid: Surveyref 9/1006, Surveynat 10/1007. Surveyfivr 17 and Surveyfivn 18: read the accid from the dump.
Dump once more and compare: only the server's own timestamps may differ.

### Helpers (write once)

```sh
cat > build/<A>/kburst.py <<'EOF'
"""usage: kburst.py KD OUT FPS SECONDS  -- queue a Kuluu burst and close at once; wait for timestamps.json."""
import json, os, socket, sys, time
sys.path.insert(0, "scripts")
import capture_keydrive as ck
kd, out, fps, secs = int(sys.argv[1]), os.path.abspath(sys.argv[2]), int(sys.argv[3]), float(sys.argv[4])
os.makedirs(out, exist_ok=True)
with socket.create_connection(("127.0.0.1", kd), timeout=5) as s:
    s.sendall((json.dumps(ck.burst_request(out, fps, secs)) + "\n").encode())
end = time.monotonic() + secs + 90
while not os.path.exists(out + "/timestamps.json") and time.monotonic() < end:
    time.sleep(0.5)
print("burst", out, os.path.exists(out + "/timestamps.json"))
EOF
```

A burst needs a visible window. Run each capture under the focus lease:
`BEADS_ACTOR=<A> python3 scripts/focus_cue.py hold --note <bead> -- bash -c '<command>'`.
The short-connection route lets keys and queries go on during a burst (reel sheet, "Take helper").

## A1. kuluu-next-yxn4.24 (and yxn4.23): event 758

Rows: "Event 758 dialogue: pause length before three lines" (npc), "Story cutscene csid 758: last-shot camera
framing" (npc). Records: `docs/event-758-pause-causes-static-implement-d433-w7-20261225.json`,
`docs/event-dialogue-pacing-observations.json`, `docs/event-turn-hold-kuluu-check-implement-d433-w33-20261225.json`.

Server: shared. `!cs` affects only the sender. Characters: Surveyfivr (reference), Surveyfivn (Kuluu).
Fixture: zone 230, `!pos 80 0 113 230`. Restore: the dump and restore above, ids 17 and 18.
Trap: charid 18 keeps `char_vars GodMode=1`. It does not matter for an event.

Launch both. Reference: `--credentials <CRED>/survey5-ref-login.json --character Surveyfivr --timing`.
Kuluu: prefix `RUST_LOG=info,event_trace=trace`, redirect output to `build/<A>/k758.log`, with
`--executable <EXE> --credentials <CRED>/survey5-nat-login.json --character Surveyfivn --menu-profile baseline --timing`.

Line driver. Enter goes 2.5 s after each new line, the same rule on both sides, with one repeat at 10 s
(the choice menu). An Enter while no line waits does nothing (pacing record, `input_between_lines`).

```sh
cat > build/<A>/lines.py <<'EOF'
"""usage: lines.py RP SOCK KD LOG [HOOK]  -- send !cs 758 on both sides and advance each line."""
import json, subprocess, sys, threading, time
sys.path.insert(0, "scripts")
import pair_drive as pd
rp, sock, kd, log = int(sys.argv[1]), sys.argv[2], int(sys.argv[3]), open(sys.argv[4], "a")
hook = sys.argv[5] if len(sys.argv) > 5 else None
once, procs = threading.Lock(), []
def run(side, c):
    mark = c.chat_mark()
    c.chat("!cs 758")
    last, due, repeated = time.monotonic(), None, True
    while time.monotonic() - last < 45:
        lines, mark = c.chat_after(mark)
        now = time.monotonic()
        for l in lines:
            if l["mode"] != (150 if side == "ref" else 152):
                continue
            log.write(json.dumps({"side": side, "mono": now, "wall": time.time(), "ev": "line", **l}) + "\n")
            last, due, repeated = now, now + 2.5, False
            if hook and "had not ruined" in (l["text"] or "") and once.acquire(blocking=False):
                procs.append(subprocess.Popen(["bash", "-c", hook]))
        if due and now >= due:
            c.keys(["enter"])
            log.write(json.dumps({"side": side, "mono": now, "wall": time.time(), "ev": "enter"}) + "\n")
            due, repeated = (None, True) if repeated else (now + 7.5, True)
        log.flush()
        time.sleep(0.2)
ts = [threading.Thread(target=run, args=a) for a in (("ref", pd.Reference(rp)), ("kuluu", pd.Kuluu(sock, kd)))]
[t.start() for t in ts]; [t.join() for t in ts]; [p.wait() for p in procs]
EOF
```

Checked (implement-d433-w62): an event line is `chat_log` mode 152 in Kuluu and 150 in the reference. Filter on
those modes; `[dbg]` lines otherwise trigger Enter presses. The text "had not ruined" is in both.

Three timing runs, no capture. Each run starts with a fresh zone-in:

```sh
PD chat '!zone 231'                  # wait 25 s
PD chat '!pos 80 0 113 230'          # wait 30 s
python3 scripts/reference_actor_flags_trace.py --port <RP> install --event-tasks --ids 0,17719554
python3 build/<A>/lines.py <RP> <SOCK> <KD> build/<A>/lines-<run>.jsonl
python3 scripts/reference_actor_flags_trace.py --port <RP> read --event-tasks --clear --out build/<A>/ref-758-<run>.json
```

Observed: the reference held the emote wait 6 updates on all three runs; Kuluu held 4 on run 1 and 3 after, so
Kuluu may keep files across the hop (not shown). The acceptance asks for a fresh zone-in only.
If run 1 and runs 2 to 3 differ at offsets 1170 or 1533, relaunch both clients and repeat.
Installing the listener after the zone-in works. The sheet's accounts (sv5) and A2's were leased by the other
host; implement-d433-w62 used `lease.py acquire --pool pair` (sv3, charid 13 and 14) with no other change.

Run 4, framing capture for yxn4.23 (not counted in the pauses). Same steps, with a hook. The span is over 50 s
at this Enter pace, so record one side per run: the Kuluu burst (65 s, 10 fps), then a run 5 with only
`capture_windows.py` (45 s). The high-angle shot starts about 3 s after the trigger line.

```sh
HOOK='python3 scripts/capture_windows.py --out build/<A>/c758/refcap --fps 15 --seconds 35 ref=pid:<RPID> & python3 build/<A>/kburst.py <KD> build/<A>/c758/kuluu 15 35; wait'
BEADS_ACTOR=<A> python3 scripts/focus_cue.py hold --note kuluu-next-yxn4.23 -- \
  python3 build/<A>/lines.py <RP> <SOCK> <KD> build/<A>/lines-4.jsonl "$HOOK"
```

The span runs from "If you had not ruined the trap..." to "Do you tire of my performance?" (w56 note on yxn4.23).
If the high-angle shot is not inside 35 s, repeat run 4 with a later trigger string.

Measure (both sides by script offset, so driver jitter does not count):

- Pause = time from the first main-thread row with an offset in [start, end] to the first row at or past the end
  offset. Ignore offsets of 2500 and more: they are subroutines, and a plain "at or past" rule reads 0.0 s.
  Reference main thread: `tasks` rows `{frame,id,offset,op,thread}`, id 17719555, thread 0; `clock[frame-1]`.
  "Oh my" 1117 to 1185. "Your lack of reaction" 1469 to 1551. "There is but one thing" 2235 to 2293.
- Updates held = frames parked at 1124, 1170, 1533 and 2285. Kuluu: count the `prepared event step` lines with
  that `exec_pointer`. Reference: frames between the offset changes in `ref-758-<run>.json`.
- Deadline releases: count the log lines `motion hold released on its deadline without a renderer finish report`
  per run. w37 counted 6, 7 and 16 per run on a loaded host.

The reducer used: `artifacts/implement-d433-w62/a1/an758.py`.

Pass: each pause within 0.1 s of the reference, median of 3 runs. Updates: 1124 4 to 5, 1170 3, 1533 3, 2285 8 to 9.
Framing (proposed by this sheet): at equal offsets from the first frame of the high-angle shot, figure centre and
height within 10 percent of the frame, roll within 5 degrees.
Golden: none. Timing and framing have no state path.
Duration: 25 minutes.

## A2. kuluu-next-o1jr: Mog House exit and 1F to 2F

Row: "Mog House exit and floor change: fade and black screen duration" (mog-house).
Records: `docs/mog-house-zone-black-screen-length-static-implement-d433-w41-20261225.json` (`paired_measurement`),
`docs/mog-house-transition-log-stamps-kuluu-check-implement-d433-w48-20261225.json` (Kuluu log lines),
`docs/mog-house-camera-paired-observations-20261203-w53.json` (menu inputs).

Server: shared. Characters: Surveyref (reference), Surveynat (Kuluu). One client at a time.
Fixture, offline, before each launch of that character (`<C>` = 9 or 10):

```sh
printf '%s\n' 'UPDATE chars SET pos_zone=230,pos_x=0,pos_y=-0.01,pos_z=0,pos_rot=192,moghouse=<C> WHERE charid=<C>;' \
  'UPDATE char_stats SET mhflag=167 WHERE charid=<C>;' |
  docker --context xi-trial exec -i xi-trial-database-1 sh -c 'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" xidb'
```

`mhflag` 167 includes the 2F bit 0x20. Restore: the dump and restore above, ids 9 and 10.

Stamps and sources:

| Stamp | Reference | Kuluu (log line) |
| --- | --- | --- |
| T0 confirm | `time.monotonic()` printed just before the Enter | `sending 0x05E MAPRECT` |
| T1 s2c 0x00B | packet tap | `0x00B LOGOUT zone change decoded` |
| T2 login sent | first datagram of the new login (tcpdump, below) | `map login sent` |
| T3 s2c 0x00A | packet tap | `0x00A LOGIN decoded` |
| T4 fade-in start | video: first frame brighter than the black | `zone-in: overlay state` fade=FadingIn |
| T5 fade-in end | video: first frame at full brightness | same line, fade=Idle |

Kuluu launch: prefix `RUST_LOG=info,kuluu::view_native::zone_transition=debug`, redirect to `build/<A>/k-o1jr-<n>.log`.
Note one offset at launch: `python3 -c 'import time;print(time.time()-time.monotonic())'`.

Reference tap, once per launch:
`python3 scripts/reference_packet_tap.py --port <RP> install --direction s2c --ids 0x00A,0x00B`, then after each
transition `python3 scripts/reference_packet_tap.py --port <RP> read --clear --out build/<A>/tap-<run>.json`.
Its `t_mono` is the clock of `capture_windows.py`.

Checked (implement-d433-w62): no packet capture is needed. `docker --context xi-trial logs -t xi-trial-map-1`
has `Zoning from zone ... (process:373)` when the server gets 0x05E and `IncreaseZoneCounter` when it gets the new
login. Calibrate the server-to-host offset on the Kuluu runs (`IncreaseZoneCounter` minus `map login sent`,
0.02 to 0.20 s) and apply the median to the reference. Record the 0x05E time too: the reference sends it after the
door fade-out, outside segments A to D. `zone_transition` PNG means include alpha; use `-alpha off` in `magick`.

Capture around each confirm (start it, wait 2 s, confirm):

```sh
# reference
python3 scripts/capture_windows.py --out build/<A>/o1jr/<run> --fps 30 --seconds 35 ref=pid:<RPID>
# Kuluu
python3 build/<A>/kburst.py <KD> build/<A>/o1jr/<run> 30 35
```

`mhflag` is in `char_stats`, not `chars`. On 2F the reference must face the door first (`numpad2` for 0.8 s,
then `tab`). Kuluu menu labels end with a period (`"Change floors."`). Fixture and restore need two statements.

Launch 1 of each client: 1F to 2F three times (go back to 1F between them; do not score 2F to 1F), then one exit.
Launches 2 and 3: one exit each, after the fixture UPDATE.

Reference inputs (check the menu with a still before the confirm):

```sh
PD key --side ref tab tab enter              # door menu; wait 3 s
PD key --side ref down down                  # "Change floors"
PD key --side ref enter                      # confirm = T0
# exit: tab tab enter; down; enter           -> "Area you entered from"
```

Kuluu inputs:

```sh
python3 -c 'import json,socket;s=socket.socket(socket.AF_UNIX);s.connect("<SOCK>");s.sendall((json.dumps({"cmd":"action","target_id":4294967041,"target_index":0,"kind":{"kind":"talk"}})+"\n").encode());s.close()'
python3 scripts/pair_drive.py --agent <SOCK> --key-drive <KD> menu-goto "Change floors"      # exit: "Area you entered from"
python3 scripts/pair_drive.py --key-drive <KD> --side kuluu key enter
```

Checked: one Enter starts either row; no second prompt.
`unchecked:` whether a clean exit can re-enter by walking back into the zone line. The relaunch is the known route.

Server side, resends: `docker --context xi-trial logs -t xi-trial-map-1 --since 10m` and count the login lines
and retry words for each character.

Pass (Bead acceptance, fixed before the trial): segments A=T1 to T2, B=T2 to T3, C=T3 to T4, D=T4 to T5.
Matched when, for both cases, median A+C+D differs by at most 0.5 s or 10 percent of the reference (the larger),
and median D differs by at most 0.25 s. Report B and the resend count. Else name the segment and a reason class.
Golden: none (timing).
Duration: 35 minutes (six launches).

## A3. kuluu-next-vxne.13: one-row growth and shrink, Kuluu only

Rows: "Chat log: a new line slides a shown log open by one row, about 0.25 s" (hud, different) and
"Chat log: a one-row idle shrink step slides, about 0.25 s" (hud).
Record and reference half: `docs/chat-row-slide-timing-paired-implement-d433-w3-20261225.json`.

Server: shared. Character: Surveynat, the last A2 Kuluu (it is in town after its exit).
Fixture: `python3 scripts/pair_drive.py --agent <SOCK> --side kuluu chat '!pos -426 -50 375 100'`, wait 25 s.
Settings are the launch defaults (Window 1 Reactive ON). Wait for the log to hide. Restore: the A2 restore.

```sh
BEADS_ACTOR=<A> python3 scripts/focus_cue.py hold --note kuluu-next-vxne.13 -- bash -c '
python3 build/<A>/kburst.py <KD> build/<A>/slide/kul-slide 30 72 & sleep 2
for i in 1 2 3 4 5 6 7 8; do
  python3 scripts/pair_drive.py --agent <SOCK> --side kuluu chat "slide row $i"; sleep 1
done; wait'
```

Checked (implement-d433-w62): an own Say line sent on the agent socket draws no row, and `/echo` typed by key-drive
opens the input line, which moves the box. Send `!where` on the agent socket instead: each reply is one row.
Measure with `artifacts/implement-d433-w62/a3/line_magick.py` (this Mac has no PIL or numpy), crop 500 900 540 695.
Run the take twice.

Measure with the w3 scripts:

```sh
mkdir -p build/<A>/slide/ref-slide
cp <MAIN>/artifacts/implement-d433-w3/slide/{line.py,steps.py} build/<A>/slide/
cp <MAIN>/artifacts/implement-d433-w3/slide/ref.edge.json build/<A>/slide/ref-slide/
cd build/<A>/slide && python3 line.py kul-slide <X0> <X1> <Y0> <Y1> && python3 steps.py
```

`<X0> <X1> <Y0> <Y1>`: a crop inside the log box that holds its top border row. The w3 values are not recorded.
Read them from one frame with the box open.

Pass: n of 5 or more for each direction; median growth and median shrink within 0.056 s of the reference
(10 percent plus one frame): growth 0.180 to 0.292 s, shrink 0.176 to 0.288 s.
Golden: none (timing).
Duration: 8 minutes.

## A4. kuluu-next-vxne.18: right-drag release and vertical pitch, Kuluu only

Rows: none names these two items. "Config > Mouse/Cam.: Camera View Normal/Chase Cam choice" is already matched.
If a value differs, add a row with `scripts/scorecard_store.py set "<scenario>" --family config --add ...`.
Records: `docs/mouse-cam-view-and-mouse-control-observations.json`,
`docs/mouse-cam-timing-paired-observations-implement-084c-w354-20261225.json`.
Reference traces with their schedules: `<MAIN>/artifacts/vxne.7-ref-c7a1/{t1,t2}-{rdrag,rdragv}.json`.

Server: shared, the same Kuluu launch. Fixture: `!pos -426 -50 375 100`, wait 12 s before each drag.
Config: Camera View Normal, Screen Edge Panning OFF, third-person axes Inverted (the defaults). Type 1 for `t1-*`,
Type 2 for `t2-*`. For Type 2, relaunch Kuluu with `--config-set mouse_control=1`.

```sh
cat > build/<A>/kmouse.py <<'EOF'
"""usage: kmouse.py KD REF_TRACE OUT  -- replay a reference mouse schedule at 30 Hz, sample the camera each frame."""
import json, socket, sys, time
kd, ref, out = int(sys.argv[1]), json.load(open(sys.argv[2])), sys.argv[3]
ev = {}
for item in ref["schedule"].split(","):
    p = item.split(":")
    msg = {"cursor": [int(p[2]), int(p[3])]} if p[1] == "move" else {"button": {"1": "left", "3": "right"}[p[2]], p[1]: True}
    ev.setdefault(int(p[0]), []).append(msg)
s = socket.create_connection(("127.0.0.1", kd), timeout=10); f = s.makefile("rb")
rows, t0 = [], time.monotonic()
for fr in range(ref["frames"]):
    time.sleep(max(0, t0 + fr / 30 - time.monotonic()))
    for m in ev.get(fr, []):
        s.sendall((json.dumps(m) + "\n").encode())
    s.sendall(b'{"query":"world_input"}\n'); e = json.loads(f.readline())["camera"]["view_euler_yxz"]
    rows.append([fr, round((time.monotonic() - t0) * 30, 2), e[0], e[1]])
json.dump(rows, open(out, "w"))
samples = ref["samples"]; samples = json.loads(samples) if isinstance(samples, str) else samples
def edge(v):
    first = next((i for i, x in enumerate(v) if abs(x - v[0]) > 0.005), None)
    last = next((i for i in range(len(v) - 1, 0, -1) if abs(v[i - 1] - v[-1]) > 0.002), None)
    return round(v[-1] - v[0], 3), first, last
for name, i, key in (("yaw", 2, "cam_yaw"), ("pitch", 3, "cam_pitch")):
    print(name, "kuluu (change, first, last)", edge([r[i] for r in rows]), "ref", edge([x[key] for x in samples]))
EOF
python3 build/<A>/kmouse.py <KD> <MAIN>/artifacts/vxne.7-ref-c7a1/t1-rdrag.json build/<A>/t1-rdrag-1.json
```

Three runs of each of the four traces. Before every run send `!pos` again and wait 14 s. Checked
(implement-d433-w62): `{"camera":...}` does not reset the pitch and sends no reply, so do not wait for one.

Known trap (Bead description): key-drive cursor moves are ignored while the cursor is locked, so a second right
drag can do nothing. If a run shows no change, relaunch for that run. No drag was ignored in 24 runs. Kuluu yaw has the opposite
sign to the reference trace; pitch has the same sign. Compare the size of the change.

Reference values (read from the traces):

| Trace | Change (rad) | First and last changed frame |
| --- | --- | --- |
| t1-rdrag yaw | +0.480 | 12, 33 (release sent at 32) |
| t2-rdrag yaw | +0.498 | 12, 33 |
| t1-rdragv pitch | +0.735 (-0.359 to 0.377) | 11, 45 |
| t2-rdragv pitch | +0.659 | 12, 33 |

Pass (proposed by this sheet, from the Bead's 3-frame tolerance and the 0.9 rule): median last changed frame within
3 of the reference; median first changed frame within 3; change within 10 percent (yaw t1 0.432 to 0.528,
t2 0.448 to 0.548; pitch t1 0.662 to 0.809, t2 0.593 to 0.725). The Type 2 pitch during a horizontal drag stays
out of scope. After each run, a last `world_input` with no input must show no more motion.
Golden: none. The camera angle is not a `pair_drive` state path.
Duration: 15 minutes.

Then stop the Kuluu client and do the A1 and A2 restores.

## Local slot for B1 and B2

```sh
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why transport --from trial --ttl 2h --note kuluu-next-yxn4.11
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds survey4-ref-login.json <MAIN>/build/<A>/ref.json
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds survey4-nat-login.json <MAIN>/build/<A>/nat.json
```

`--why transport` starts every zone and runs the ships. Characters: Surveyfour (reference), Surveyfoun (Kuluu),
both in the copy. No restore: the slot's database is discarded on release. A slot with no login for 20 minutes is
released. Launch both with `--server-ports`, as in the reel sheet "Launch". Add to the Kuluu launch
`RUST_LOG=info,event_trace=trace` and a log file.

Boarding clock: `python3 scripts/vana_time.py ferry selbina_mhaura 1` prints `addtime_seconds`, the real seconds
until the 08:00 departure. Do not send `!addtime`: a forward jump ends the map sessions (reel sheet, group B).
Departures repeat every 19.2 real minutes. Plan B1 inside that wait.

## B1. kuluu-next-dwfc.2.16 endings, with kuluu-next-yxn4.136 resend count

Run by implement-d433-w64 on 2026-12-25. Corrections:

- Slot 0 containers are `xi-local-<name>-1` with no slot number; the map server UDP port was 57430. The tcpdump command works.
- Header bytes 0 to 3 are clear. Client ports are NAT ports: find the reference by the window where only it sends GM lines.
- Status events repeat. Take idle as the first status 0 after the first result status.
- `setAnimation(59)` or `(60)` during the cast wait gives the result without a bite. The rod does not break.
- Kuluu got about 4 bites in 30 casts, the reference 3 of 3 (kuluu-next-dwfc.2.18). Plan forced results.
- A character's old bait stack runs out and unequips. Equip the worm again before a reference run.

Rows: dwfc.2.16: the craft rows "Fishing: release delay after ..." for Hume M (status 58, 59, 60, 62).
yxn4.136: "Unanswered event talk or update: c2s 0x01A and 0x05B resend cadence" (npc; measurement only, no score).
Records: `docs/fishing-send-cadence-observations-implement-0e8f-w43-20261224.json`,
`docs/fishing-paired-observations-survey-131d-w44-20261205.json` (reference means),
`docs/map-transport-resend-observations-yxn4-125-20261225.json`,
`docs/map-transport-resend-kuluu-check-yxn4-125-20261225.json`.

Fixture, both characters: `!pos 44.5 1.04142 -44.5 248`, heading 64 (set it with
`synthetic_provider.py local <N> sql 'UPDATE chars SET pos_rot=64 ... WHERE charid IN (15,16)'` before login,
with `pos_zone=248,pos_x=44.5,pos_y=1.04142,pos_z=-44.5`). Then:

```sh
PD chat '!setskill 48 20'
PD chat '!additem 17391'
PD chat '!additem 17396 99'
PD chat '/equip range "Willow Fishing Rod"'
PD chat '/equip ammo "Little Worm"'
```

Packet capture, in the background, for the whole of B1 (`<PORT>` is the map server's UDP port):

```sh
docker ps --format '{{.Names}} {{.Ports}}' | grep "xi-local-<N>-map"
docker run --rm --net container:xi-local-<N>-map-1 --cap-add NET_ADMIN --cap-add NET_RAW alpine sh -c \
  'apk add --no-cache tcpdump >/dev/null 2>&1 && exec timeout 900 tcpdump -ni eth0 -U -w - udp' > build/<A>/b1.pcap
```

`unchecked:` this container command (w43 used tcpdump in the same netns, but stored only its text output), the
package download, and the port listing.

### Endings (Kuluu)

```sh
cat > build/<A>/fish.py <<'EOF'
"""usage: fish.py SOCK KD LOG CASE...  CASE = caught | break60 | rod59 | release62"""
import sys, time
sys.path.insert(0, "scripts"); sys.path.insert(0, "/Volumes/Kuluu/src/kuluu/artifacts/implement-0e8f-w43")
import tap, kuluu_fish_bot as fb
t = tap.Tap(sys.argv[1], int(sys.argv[2]), sys.argv[3])
status = lambda *s: (lambda r: r["kind"] == "ev" and r["data"].get("type") == "self_server_status" and r["data"]["status"] in s)
for case in sys.argv[4:]:
    time.sleep(6); m = t.mark()
    t.s.sendall(b'{"cmd":"fish"}\n')
    cast = t.wait(status(56), 15, m)
    if not cast: print(case, "no cast"); continue
    if case == "release62":
        time.sleep(5); t.key("enter")
    else:
        fight = t.wait(status(57), 30, m)
        if not fight: print(case, "no fight"); continue
        if case == "break60":
            time.sleep(3.2); t.key("enter")
        elif case == "rod59":
            time.sleep(1.0); t.gm("!exec player:setAnimation(59)")
        else:
            bot, i = fb.Bot(t.key, "left", "right"), m
            while bot.result is None and t.wait(lambda r: True, 45, i):
                with t.lock:
                    new, i = t.events[i:], len(t.events)
                for r in new:
                    if r["kind"] == "ev": bot.feed(r["data"])
    end = t.wait(status(58, 59, 60, 61, 62), 60, m)
    idle = t.wait(status(0), 30, m)
    print(case, end and end["data"]["status"], end and idle and round(idle["t"] - end["t"], 3))
EOF
python3 build/<A>/fish.py <SOCK> <KD> build/<A>/fish.jsonl caught caught caught caught caught break60 break60 break60 break60 break60 rod59 rod59 rod59 release62 release62 release62 release62 release62
```

Standard keyboard: the fight arrows are `left` and `right` (`kuluu_fish_bot.py --help`).
A case that ends in another status is that other ending; count it there. After `rod59`, add a rod
(`!additem 17391`, `/equip range ...`). `rod59` is a server-forced status, as in the w40 and p16 records.
`unchecked:` that `status(0)` follows the result in the agent events without a second event of the same status.
The first idle after the cast is taken, so check in `fish.jsonl` that it comes after the result.

Pass: each median within 0.3 s of the reference mean (w44): 58 5.80 s, 59 5.07 s, 60 4.92 s, 62 3.71 s.
n of 5 or more (59: 3). If one is outside, retune its constant in `kuluu-session/src/fishing.rs` in a later lane.
Golden: none. The record says goldens cover state, not timing.

### Resend count (both clients, same inputs)

Each client casts three times and plays each fight to a catch. Kuluu: the first three `caught` cases above count.
Reference, after the Kuluu cases:

```sh
for i in 1 2 3; do python3 scripts/reference_fishing_arrow_clock.py --port <RP> fight --plan c200 \
  --enter-after-zero-ms 1000 --out build/<A>/ref-fight-$i.json; sleep 8; done
```

Note the host time at the start and end of each client's three casts. Then, after the capture ends:

```sh
cat > build/<A>/resends.py <<'EOF'
"""usage: resends.py PCAP MAPPORT T0 T1  -- count repeated server datagram numbers per client port in [T0,T1] (epoch)."""
import collections, struct, sys
data, port, t0, t1 = open(sys.argv[1], "rb").read(), int(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4])
e = "<" if data[:4] == b"\xd4\xc3\xb2\xa1" else ">"
assert struct.unpack(e + "I", data[20:24])[0] == 1, "expects an Ethernet capture"
off, s2c, acks = 24, collections.defaultdict(list), collections.defaultdict(list)
while off + 16 <= len(data):
    sec, usec, n, _ = struct.unpack(e + "IIII", data[off:off + 16]); p = data[off + 16:off + 16 + n]; off += 16 + n
    ip = p[14:]
    if len(ip) < 32 or ip[9] != 17 or not t0 <= sec + usec / 1e6 <= t1: continue
    udp = ip[(ip[0] & 15) * 4:]; sport, dport = struct.unpack(">HH", udp[:4])
    seq, ack = struct.unpack("<HH", udp[8:12])
    if sport == port: s2c[dport].append(seq)
    elif dport == port: acks[sport].append((seq, ack))
for client, v in s2c.items():
    c = collections.Counter(v)
    print("client port", client, "server datagrams", len(v), "numbers", len(c), "repeated", sum(k > 1 for k in c.values()),
          "max sends", max(c.values()), "client datagrams", len(acks[client]))
EOF
python3 build/<A>/resends.py build/<A>/b1.pcap <PORT> <T0> <T1>
```

Header bytes 0 to 1 are the sender's datagram number, 2 to 3 the number it acknowledges (LSB
`map_networking.cpp`, `server_packet_id` and `client_packet_id`). `unchecked:` that these four bytes are clear
on the wire for both clients. A run of rising numbers in the output proves it.

Pass: none. Record, for each client: server datagrams, repeated numbers, share repeated, max sends, and the
acknowledgement lag per datagram. The reason class waits on the user.
Golden: none.
Duration B1: 20 minutes.

## B2. kuluu-next-yxn4.11: "All aboard!" to the first ship shot

Run by implement-d433-w64 on 2026-12-25. Corrections:

- The line is `Humilitie : All aboard!`. The legs are `vana_time.py ferry selbina_mhaura 1`, `3`, `5` (08:00, 16:00, 24:00).
- Start the reference capture about 20 s before the departure, or the line's first frame is lost.
- The reference keeps the line on the first ship shot. It expires about 5 s after it is drawn.

Rows: "Ferry departure cutscene" (transport, matched; rescore only if it differs).
Records: implement-d433-w57 note on the Bead, `docs/ferry-arrival-log-idle-hide-observations-20261221.json`,
reference frames `<MAIN>/artifacts/parity-survey-61fc/w6/ref3` (dw25 to dw32) and `ref4` (md22 to md24),
fixture `<MAIN>/artifacts/parity-survey-61fc/w6/notes.md`.

Server: the B1 slot. Both characters. Baseline profile, `--timing`.

```sh
PD chat '!addkeyitem FERRY_TICKET'
python3 scripts/vana_time.py ferry selbina_mhaura 1        # real seconds to 08:00 (or the next departure)
```

Board after the ship docks, at about 06:40 to 07:00 Vana (the arrive leg): `PD chat '!pos 10 -2.4 -68 248'`.
If a character stood in the area before the ship docked, move it out and in again (w6 notes).
`unchecked:` the legs of the other two departures in a Vana day; `vana_time.py ferry` prints the next one.

Capture, started on the line:

```sh
cat > build/<A>/aboard.py <<'EOF'
"""usage: aboard.py SOCK KD RPID KPID OUT  -- wait for the 'All aboard' line, then record both clients."""
import subprocess, sys, time
sys.path.insert(0, "scripts")
import pair_drive as pd
sock, kd, rpid, out = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[5]
k = pd.Kuluu(sock, int(kd)); mark = k.chat_mark()
while True:
    lines, mark = k.chat_after(mark)
    if any("aboard" in (l["text"] or "").lower() and "ready to board" not in l["text"] for l in lines): break
    time.sleep(0.2)
print("line at", time.monotonic(), flush=True)
ref = subprocess.Popen(["python3", "scripts/capture_windows.py", "--out", out + "/refcap", "--fps", "10",
                        "--seconds", "75", "ref=pid:" + rpid])
for n in (1, 2):
    subprocess.run(["python3", "build/<A>/kburst.py", kd, f"{out}/kuluu{n}", "10", "35"])
ref.wait()
EOF
BEADS_ACTOR=<A> python3 scripts/focus_cue.py hold --note kuluu-next-yxn4.11 -- \
  python3 build/<A>/aboard.py <SOCK> <KD> <RPID> <KPID> build/<A>/ferry
```

Start it before 07:59 Vana. `unchecked:` the exact text of the Selbina line; w57 quotes 'All aboard!'.
Ten frames a second is above the 4 the Bead asks. The second burst starts just after the first; note the gap.
The first ship shot is in the first burst or the second. The c103 cliff shot (w6 `ref3/dw32.png`) is in the second.

Pass (proposed by this sheet):

- The first ship-shot frame shows the 'All aboard!' line in both clients, or in neither.
- The time from the line to the frame where the log is gone differs by at most 0.5 s.
- The time from the line to the first ship shot differs by at most 2 s (the fixed-second tolerance of the implement-e757-w44 Mhaura departure score).
- At the cliff shot, note whether Kuluu draws a dark structure that the reference does not. File it if so.

Golden: none. Drawn log and shot are not state paths.
Duration: 10 minutes after the departure, plus at most 19 minutes of wait (filled by B1).

End: stop both clients, then `BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> lock release`.

## After the span

Write one record under `docs/` per scored trial, put evidence under `artifacts/<A>/`, score rows with
`scripts/scorecard_store.py set`, and add the captured reference frames with `scripts/reference_frames.py add`.

## Durations

A1 25, A2 35, A3 8, A4 15, B1 20, B2 10 minutes, plus 10 minutes of launches and leases outside them and up to
19 minutes of ferry wait not covered by B1. About 2 hours 15 minutes. These are planning estimates, not measured.

## Unchecked, in one list

- Nothing was run. The helper scripts in this sheet were only compiled by Python's parser.
- A1: run by implement-d433-w62; still open: motion files after a zone hop.
- A2: re-entry by walking (the relaunch was used). Run by implement-d433-w62; its Kuluu captures ran 27.3 to
  28.0 FPS.
- A3: run by implement-d433-w62 (see the section).
- A4: run by implement-d433-w62.
- B1 and B2: run by implement-d433-w64 (see the sections).
