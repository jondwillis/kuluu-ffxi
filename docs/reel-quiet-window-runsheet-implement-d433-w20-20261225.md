# Run sheet: reel quiet window, paired capture (kuluu-next-k6rwp.2)

Author: implement-d433-w20, 2026-12-25. File-only. Nothing here was run: no client, server, lease, lock or build.
Scripts and flags were checked against `--help` and source. Lines marked UNCHECKED were not.
implement-d433-w40 ran group A on 2026-12-25 with build `9466a341e`; its takes are in
`docs/reel-takes-20261225.json`. implement-d433-w43 ran group B the same day; group D is still unrun.
implement-d433-w45 ran group C the same day. implement-d433-w53 ran group D with build `d58be4bf0`; see "Group D as run".
Not in this runsheet: `ceizak-event-36`. It stays with the MacBook session (kuluu-next-yo5ip) until its fixes land.

Placeholders: `<A>` actor, `<SOCK>` agent socket, `<KD>` key-drive port, `<RP>` reference control port,
`<KPID>` `<RPID>` client PIDs, `<N>` local slot, `<AUTH,DATA,VIEW,SEARCH>` slot ports, `<REFCRED>` `<NATCRED>`
absolute credential files, `<REFNAME>` `<NATNAME>` characters, `<EXE>` and `<REV>` the Kuluu build.
The Bead names the build: `<REV>` = `8c645b35d`,
`<EXE>` = `/Volumes/Kuluu/src/kuluu/build/implement-d433/kuluu-8c645b35d` (present on the Mac mini on 2026-12-25).

Run every command from the worker worktree. Prefix each `bd`, lease, host_capacity, run-client, run-reference and
server command with `BEADS_ACTOR=<A>`.

## Preconditions (before each group)

```sh
pgrep -x cargo; pgrep -x rustc                     # both print nothing
python3 scripts/host_capacity.py                   # 0 Kuluu + 0 reference clients of other actors
BEADS_ACTOR=<A> python3 scripts/host_capacity.py reserve --actor <A> --pair
BEADS_ACTOR=<A> python3 scripts/host_capacity.py quiet --actor <A> --ttl 20m
```

- The screen is unlocked. Both windows are unoccluded. Nobody touches keyboard or mouse during a take.
- A quiet hold stops new builds only. Renew it (same command) before it ends. Stop if the load rises, and record the shots left.
- `reel.py shot list` shows the shot ids. All ids used here exist in `docs/reel-shots.json`.

## Common steps

### Launch (each in the background, output to a log)

Shared server (groups A, D):

```sh
BEADS_ACTOR=<A> python3 scripts/run-reference.py --credentials <REFCRED> --character <REFNAME> --timing
BEADS_ACTOR=<A> python3 scripts/run-client.py --executable <EXE> --credentials <NATCRED> --character <NATNAME> --menu-profile baseline --fps-cap 60
```

Local slot (groups B, C): add `--server-ports <AUTH,DATA,VIEW>` to the reference line and
`--server-ports <AUTH,DATA,VIEW,SEARCH>` to the Kuluu line.

Read `<RP>`, `<KD>`, `<SOCK>` and the PIDs from the logs. Do not set ports. Below, `PD` means:

```sh
python3 scripts/pair_drive.py --ref-port <RP> --agent <SOCK> --key-drive <KD>
```

`PD` is shorthand in this sheet, not a shell variable (zsh does not split a variable). Write the full command.

### Match (before every take)

```sh
PD preflight --match-focal                 # must exit 0: zone, focal, Vana hour; weather is not a preflight field
PD state --path player                     # position and heading agree on both sides
PD state --path env.weather                # reads weather on both (checked in group A)
PD capture --out build/<A>/reel/match --name <shot>     # look at both stills before the take
```

### Take helper (write once)

A Kuluu burst through `capture_keydrive.py --burst` keeps the key-drive connection until it ends, and the listener
serves one peer. Keys sent meanwhile fail. This helper sends the same `capture_burst` request on a short connection
that closes at once (the route `cast_capture.py` uses; the listener keeps a queued burst after close). Keys and
chat lines then work during the take.

```sh
mkdir -p build/<A>/reel
cat > build/<A>/reel/take.py <<'EOF'
"""usage: take.py OUT KEYDRIVE_PORT REF_PID SECONDS 'ACTION SHELL COMMAND'"""
import json, os, socket, subprocess, sys, time
sys.path.insert(0, "scripts")
import capture_keydrive as ck
out, port, refpid, secs, action = sys.argv[1], int(sys.argv[2]), sys.argv[3], float(sys.argv[4]), sys.argv[5]
kdir, rdir = os.path.abspath(out + "/kuluu"), os.path.abspath(out + "/refcap")
ref = subprocess.Popen(["python3", "scripts/capture_windows.py", "--out", rdir, "--fps", "30", "--seconds", str(secs),
                        "--scale", "1", "--quality", "0.95", "ref=pid:" + refpid])
end = time.monotonic() + 60
while not os.path.exists(rdir + "/ref/f000000.jpg"):
    if ref.poll() is not None or time.monotonic() > end:
        sys.exit("take: no first reference frame")
    time.sleep(0.05)
os.makedirs(kdir, exist_ok=True)
if os.path.exists(kdir + "/timestamps.json"):
    sys.exit("take: use a new OUT directory")
with socket.create_connection(("127.0.0.1", port), timeout=5) as s:
    s.sendall((json.dumps(ck.burst_request(kdir, 30, secs)) + "\n").encode())
time.sleep(2)                                   # leading handle
act = subprocess.Popen(["bash", "-c", action])
refrc = ref.wait()
end = time.monotonic() + 120
doc = None
while doc is None and time.monotonic() < end:
    try:
        doc = json.load(open(kdir + "/timestamps.json"))
    except (OSError, ValueError):
        time.sleep(0.2)
if doc is None:
    sys.exit("take: no Kuluu timestamps.json")
# A burst abandoned for missing readbacks leaves frame files that timestamps.json does not list,
# some written after this point. reel.py needs one time per file, so wait, then move them aside.
time.sleep(10)
listed = {f["file"] for f in doc.get("frames", [])}
extra = [n for n in os.listdir(kdir) if n.endswith(".png") and n not in listed]
if extra:
    os.makedirs(out + "/unlisted", exist_ok=True)
    for n in extra:
        os.rename(os.path.join(kdir, n), os.path.join(out, "unlisted", n))
    print("moved", len(extra), "unlisted frames")
ok, why = ck.verdict(doc, kdir, 24, 0.1)
print("reference exit", refrc, "| kuluu", "PASS" if ok else "FAIL " + "; ".join(why))
print("action exit", act.wait())
EOF
```

A take runs under the focus lease (the burst needs a visible window):

```sh
BEADS_ACTOR=<A> python3 scripts/focus_cue.py hold --note kuluu-next-k6rwp.2 -- \
  python3 build/<A>/reel/take.py build/<A>/reel/<shot>-1 <KD> <RPID> <SECONDS> "$ACTION"
```

Set `ACTION='...'` (given per shot) in the same shell call as the take command.

The first-frame signal `refcap/ref/f000000.jpg` works.
Both 45 s bursts were abandoned (`readbacks missing`) about 42 s in. File with `--to 40`, or keep a burst under 40 s.
Cut a single gap over 100 ms with `--from/--to`. `reel.py` must time a burst by `client_elapsed_s`: `readback_s` is
the later GPU delivery and shows false gaps of seconds (see the patch named in `docs/reel-takes-20261225.json`).
If a burst costs Kuluu so much that a side fails, record one `capture_windows.py` run over both windows instead
(`ref=pid:<RPID> kuluu=pid:<KPID> --fps 30 --scale 1 --quality 0.95`, the Bead note's method), and say so in the take note.
The verify skill says ScreenCaptureKit can return stale Kuluu frames: check the new-pictures rate.

### File and pass rule

```sh
python3 scripts/reel.py take <shot> --capture build/<A>/reel/<shot>-1/refcap --kuluu build/<A>/reel/<shot>-1/kuluu \
  --kuluu-commit <REV> --from <S> --to <S> --note "<text>"
```

Pass: both printed sides say `use as video`, each with 24 or more new pictures a second.
Fail: refilm once (new directory `-2`), then `reel.py drop <shot> --take <TAKE>` for the bad take and record the cause.
`--static` is not used for any shot here. Handles: 2 s before and after the action, inside `--from/--to`.

### Keep out of frame

- GM lines in the chat log. Wait 30 s after the last GM line before a take (Kuluu's log box hides about 5 s per line).
  Do not pass `--chat-keep-visible`. Whether the reference log box also clears is UNCHECKED: read the match still.
- Typed chat input lines, debug overlays, system dialogs, the launcher footer (no launcher shot here).
- Window title bars and the black rounded corners stay in the footage; crop them in the edit (docs/reel.md).

## Group A: shared server, West Ronfaure

Server: shared `xi-trial`; no acquire line. No `!addtime` or `!setweather`.

```sh
BEADS_ACTOR=<A> python3 scripts/lease.py acquire --pool pair --note kuluu-next-k6rwp.2 --ttl 30m
BEADS_ACTOR=<A> python3 scripts/lease.py acquire zone:100 --ttl 30m --note kuluu-next-k6rwp.2    # exit 3: skip spell-cast-pair, do not wait
```

Then Launch.

### A1. west-ronfaure-walk (45 s)

Fixture: zone 100, `!pos -203 -29.5 -9`, Vana 18:00, any weather (note it). Matches reel-shots.json and the Bead.
No stored walk key schedule exists. The w56 record stood still at this spot. The script below walks clear in both
clients and ends at the same view (group A).

```sh
python3 scripts/vana_time.py to --at 18:00        # wait that many seconds; never send !addtime here. A cycle is 57.6 min; if too long, note the hour
PD chat '!pos -203 -29.5 -9 100'
PD face -203 -29.5 -9 -203 40                     # heading north; both cameras match
cat > build/<A>/reel/walk.jsonl <<'EOF'
{"do":"key","keys":["numpad8"],"hold":4}
{"do":"sleep","s":1}
{"do":"key","keys":["numpad8"],"hold":4}
{"do":"key","keys":["numpad4"],"hold":0.6}
{"do":"key","keys":["numpad8"],"hold":4}
{"do":"sleep","s":2}
{"do":"key","keys":["numpad4"],"hold":0.6}
{"do":"key","keys":["numpad8"],"hold":4}
{"do":"key","keys":["numpad8"],"hold":4}
EOF
```

Run Match. `--side both` presses one side, then the other, so start two one-sided scripts together:

```sh
ACTION='python3 scripts/pair_drive.py --ref-port <RP> --side ref script build/<A>/reel/walk.jsonl & python3 scripts/pair_drive.py --key-drive <KD> --side kuluu script build/<A>/reel/walk.jsonl; wait'
# take with <SECONDS> = 45, --from 0 --to 45
```

Audio is wanted by the shot's "what" text. These recorders take no sound; record that gap in the take note.
Open risk: both characters stand on one spot, so each client draws the other PC on top of its own.
Offsetting them breaks the matched camera. Do not use `!hide`: it draws your own character translucent.
The reference log box hides too, but a GM line was still on screen about 45 s after it was sent. Read the match still.
Before the next shot, `PD chat '!pos -203 -29.5 -9 100'` again.

### A2. spell-cast-pair refilm (12 s)

Fixture: a held Forest Hare (17187005, seen at this spot by w56) and Holy (spell id 21) from both, on one mob.
Disagreements: reel-shots.json names `burst_capture.py or cast_capture.py`; neither is used, because `cast_capture.py`
has no quality flag (it records at 0.6). The stored take was a Blink self cast; the Bead asks for a held mob.
Both characters join one party so that one claim serves both. Party, hold and Holy work (group A).
Surveyref and Surveynat already know Holy, so `!addspell` is not needed. `<IDX>` of 17187005 is 189.
`PD face` with a changed heading turned the Kuluu camera but not the reference camera. Keep the heading north and
move the mob aside instead.
Restore jobs and positions by UPDATE after both clients exit, then read them back.

```sh
PD state --path player                                                          # jobs; record them before any change
PD chat '!addspell 21'
PD chat '!changejob 3 99'                                                       # only when the main job is not WHM; restore after
PD chat '!zone 100'                                                             # the reference spell list refreshes on zone-in
PD chat '!pos -203 -29.5 -9 100'
PD chat --side ref '/pcmd add <NATNAME>'
PD chat --side kuluu '/join'
PD state --scene --side kuluu                                                   # read the hare's id and act_index <IDX>; it must be listed
PD hold-mob 17187005 -200.5 -29.5 -4 --side ref                                 # aside, so no PC hides it
PD face -203 -29.5 -9 -203 -5
PD chat '!mp 9999'
python3 scripts/reference_target.py --port <RP> --index <IDX> --wait 20         # must report the Forest Hare
cat > build/<A>/reel/cast.py <<'EOF'
import json, socket, sys
sys.path.insert(0, "scripts")
import cast_capture as cc, pair_drive as pd
rp, sock, idx = int(sys.argv[1]), sys.argv[2], int(sys.argv[3])
s = socket.socket(socket.AF_UNIX); s.connect(sock)
pd.Reference(rp).chat('/ma "Holy" <t>')
s.sendall((json.dumps(cc.cast_action(21, 17187005, idx)) + "\n").encode())
s.close()
EOF
```

Run Match. A second agent-socket client can block `pair_drive` GM lines, so `cast.py` closes at once.

```sh
ACTION='python3 build/<A>/reel/cast.py <RP> <SOCK> <IDX>'
# take with <SECONDS> = 12, --from 0 --to 12
```

Restore after the take (and the recorded main job, when changed), then release the zone:

```sh
PD chat --side ref '!exec local m=GetMobByID(17187005);m:setMobMod(xi.mobMod.NO_MOVE,0);m:setUnkillable(false)'
PD chat --side ref '/pcmd leave'
PD chat --side kuluu '/pcmd leave'
BEADS_ACTOR=<A> python3 scripts/lease.py release zone:100
```

Then stop both clients (see Cleanup).

## Group B: local server, `--why time`

```sh
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why time --full --from trial --ttl 1h --note kuluu-next-k6rwp.2
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds jw-ref-login.json /Volumes/Kuluu/src/kuluu/build/<A>/reel/ref.json
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds jw-nat-login.json /Volumes/Kuluu/src/kuluu/build/<A>/reel/nat.json
```

`--full` is added because the shots set weather. `<REFNAME>` = Shadecheck, `<NATNAME>` = Shadenative.
A slot with no logged-in client for 20 minutes is released. Then Launch.

Clock rule: a running client re-reads the clock only at zone-in. Send `!addtime` once, then zone, then `!pos`.
`vana_time.py to` prints the `!addtime N` value counted from the real clock.
A forward jump with a client logged in ends every map session (the server's `cleanupSessions`); GM lines then
appear as plain Say text. After a forward `!addtime`, stop the clients, run
`UPDATE char_flags SET disconnecting=0` for both characters, and launch again. The offset survives.
A backward jump (new `N` below the current one) keeps the sessions.
Use `--lead-vmin 100` or more: setup takes about 3 real minutes, 75 Vana'diel minutes.

### B1. weather-and-night refilm (40 s)

Fixture: La Theine (102) `!pos -559 -80 680` (pose of implement-1462-w89), 18:40, weather 1 (sunshine) to 6.
Disagreement: the shot says "dusk to night". One 40 s take covers about 17 Vana minutes, and a time jump needs a
zone-in. This take shows dusk darkening and a live weather change. Optionally file a second take at 22:00.

```sh
python3 scripts/vana_time.py to --at 18:40 --lead-vmin 30
PD chat --side ref '!addtime <N>'
PD chat '!zone 230'                      # wait 25 s
PD chat '!pos -559 -80 680 102'          # wait 25 s
PD chat --side kuluu '!exec player:setWeather(1)'   # wait 8 s; read env.weather.weather
PD face -559 -80 680 -559 580            # south: the wide vista (checked in group B); both cameras match
```

Run Match, wait 30 s.

```sh
ACTION="python3 scripts/pair_drive.py --ref-port <RP> --agent <SOCK> --key-drive <KD> --side kuluu chat '!exec player:setWeather(6)'"
# take with <SECONDS> = 35, --from 2 --to 35
```

`!exec player:setWeather` prints no chat line on either side (checked). `!exec player:getZone():setWeather` changes
nothing. `pair_drive` needs `--ref-port` with `--agent`, or it refuses a weather line as an unknown server.
A 35 s request made a 42 s Kuluu burst (25 fps) with no gap after 2 s.

### B2. kamihr-ice-cluster (15 s)

Fixture: zone 267, `setPos(444,62,-276)` facing (444,-284), first person, 19:00, clear (weather 1). Matches both texts.

```sh
python3 scripts/vana_time.py to --at 19:00 --lead-vmin 30
PD chat --side ref '!addtime <N>'
PD chat '!zone 230'                      # wait 25 s
PD chat '!pos 444 62 -276 267'           # wait 25 s
PD chat --side ref '!setweather 1'       # wait 5 s
PD face 444 62 -276 444 -284             # wait 6 s
PD key numpad5                           # first person (checked in group B); send it again to leave
```

In first person each client draws the other PC's head in front of the camera, so one paired recording fails.
Film one side at a time. Move the other character 14 yalms behind the camera (`setPos(444,62,-262,64)`), then
record. Send the move from the side that is not filmed, so no GM line reaches the filmed log:
`PD chat --side kuluu '!exec player:setPos(444,62,-262,64)'` for the reference take, then
`PD chat --side ref '!exec GetPlayerByName("<NATNAME>"):setPos(444,62,-276,64)'` and
`PD chat --side ref '!exec player:setPos(444,62,-262,64)'` for the Kuluu take. Wait 45 s after a move.
Run `take.py` twice (<SECONDS> = 19) and file `--capture <first>/refcap --kuluu <second>/kuluu --from 2 --to 17`.
Say in the note that the sides are not simultaneous.

### B3. al-zahbi-orb (20 s)

Fixture: Al Zahbi (48) `!pos 54.229 0 119.506 48`, `!cs 9`. No key is needed (the w48 driver sent none).

```sh
PD chat '!pos 54.229 0 119.506 48'       # wait 25 s
```

Run Match, wait 30 s.

```sh
ACTION='python3 scripts/pair_drive.py --ref-port <RP> --agent <SOCK> --key-drive <KD> chat "!cs 9"'
# take with <SECONDS> = 34, --from 8 --to 28
```

The plate shot is at about 20 to 25 s of the take, and `--from 8 --to 28` holds the black fade, the door and the
plate (checked in group B). `!cs 9` leaves no GM line on screen. Press Enter four times afterwards to end the event.

Cleanup: stop both clients, then `BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> lock release`.

## Group C: local server, Trove (synthetic provider, not LSB behaviour)

Shot `trove-chest-fade` (8 s each, two reveals). reel-shots.json names the w37 fixture; the method here is w73's
(both clients at one pose, one GM reveal), which the Bead note asks for.

```sh
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why overlay --full --from trove-chests --ttl 1h --note kuluu-next-k6rwp.2
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> stage-fixture aman-trove-horlais-139
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds jw-ref-login.json /Volumes/Kuluu/src/kuluu/build/<A>/reel/ref.json
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds jw-nat-login.json /Volumes/Kuluu/src/kuluu/build/<A>/reel/nat.json
```

The `trove-chests` snapshot is on the Mac mini. Launch both. Kuluu (Shadenative, charid 8) enters by orb trade:

```sh
PD chat '!zone 139'                                                    # both; the reference must be in 139 before setPos
PD chat --side kuluu '!exec player:delItem(9275, 1)'
PD chat --side kuluu '!additem 9275'
PD chat --side kuluu '!exec player:setPos(-502.9, 158.29, -209.5, 64)' # wait 12 s
python3 scripts/synthetic_provider.py local <N> sql 'select slot from char_inventory where charid=8 and itemId=9275 and location=0'
python3 - <<'EOF'
import json, socket
s = socket.socket(socket.AF_UNIX); s.connect("<SOCK>")
s.sendall((json.dumps({"cmd": "npc_trade", "target_id": 17347120, "target_index": 560, "offer": [[<SLOT>, 1]]}) + "\n").encode())
s.close()
EOF
# wait 12 s; the entry menu opens
PD key --side kuluu down                                               # wait 4 s
PD key --side kuluu enter                                              # A.M.A.N. Trove (Mars); wait 35 s
PD chat --side kuluu '!exec player:printToPlayer(tostring(player:getBattlefield():getLocalVar("MimicId")))'
PD state --scene --side kuluu                                          # read <MIMIC> from the chat line
PD chat '!exec player:setPos(-396, 93.8, -52, 64)'                     # wait 25 s
```

Kuluu camera (w73 values), sent once:

```sh
python3 -c 'import json,socket; s=socket.create_connection(("127.0.0.1",<KD>)); s.sendall((json.dumps({"camera":{"yaw":3.1416,"pitch":0.4,"distance":8}})+"\n").encode()); s.close()'
```

The reference keeps its default camera. Run Match, wait 30 s. Then:

```sh
ACTION='sleep 1; python3 scripts/pair_drive.py --agent <SOCK> --side kuluu chat "!exec xi.amanTrove.onChestTrigger(player, GetMobByID(<MIMIC>))"'
# take with <SECONDS> = 12, --from 0 --to 10
```

Reveal 2 needs a new battlefield. Stop both clients, `local <N> lock release`, acquire again and repeat this group
(about 4 minutes). In the same hold, a second orb trade after `player:leaveBattlefield(1)` and `!zone 139` opened
no entry menu (tried twice, group C). `pair_drive.py` accepts no shell variable for its flags in zsh: put them in
a small wrapper script.
Both takes go under `trove-chest-fade`. The mimic attacks Kuluu after the reveal; that is outside the fade.

The Bead note also asks to score kuluu-next-8g2j (onset, half, end within 0.15 s). kuluu-next-8g2j notes already
record a passed check by implement-084c-w398, so no score is needed for the reel. Report the take only.

## Group D: events (shared server)

Server: shared; events started with `!cs` or `startEvent` affect only the sender. Lease and Launch as in group A
(no zone lease). Keys go through `replay-keys` with `--side both`, on the short-connection take helper.

### D1. jugner-s-event-200 (40 s)

Fixture: Jugner Forest [S] (82), `!pos 78 0 278 82`, `!exec player:startEvent(200)`. reel-shots.json gives no position;
the position is from implement-0e8f-w47.
No stored key schedule. Make one from the w54 run4 Enter times (23 keys, first at 14.45 s, parsed by
`pair_drive.parse_schedule` on 2026-12-25). Those times are Kuluu-only and from a loaded host, so whether they advance
every dialog in both clients is UNCHECKED.

```sh
python3 - <<'EOF'
import json
rows = [json.loads(l) for l in open('/Volumes/Kuluu/src/kuluu/artifacts/implement-0e8f-w54/run4.jsonl')]
t0 = rows[0]['unix']
json.dump({"event": {"zone": 82, "id": 200}, "setup": [], "start": "!exec player:startEvent(200)",
           "keys": [{"t": round(r['unix'] - t0, 2), "key": "enter"} for r in rows if r.get('ev') == 'enter']},
          open('build/<A>/reel/event-200.json', 'w'))
EOF
PD chat '!pos 78 0 278 82'               # wait 25 s
```

Run Match, wait 30 s.

```sh
ACTION='python3 scripts/pair_drive.py --ref-port <RP> --agent <SOCK> --key-drive <KD> replay-keys build/<A>/reel/event-200.json --no-setup'
# take with <SECONDS> = 110 (the event runs about 100 s); file a 40 s span, for example --from 0 --to 45
```

The shot wants the walk-in and the removal at the end. File two takes (--from 0 --to 40 and --from 70 --to 108)
when one 40 s span cannot hold both. Check after the run that both sides left the event (`PD state --path player`).

### D2. feiyin-event-14 (20 s)

Fixture: Fei'Yin (204), `!pos -186 0 190 204`, `!cs 14`, no Enter before the dialog. Rukususu (17613240) must be
loaded first. reel-shots.json says only "Fei'Yin, event 14"; position from implement-0e8f-w51.
No stored schedule. Shortest one: a single Enter after the take's span (dialog opens near 6.3 s).

```sh
echo '{"event":{"zone":204,"id":14},"setup":[],"start":"!cs 14","keys":[{"t":25,"key":"enter"}]}' > build/<A>/reel/event-14.json
PD chat '!pos -186 0 190 204'            # wait 30 s
PD state --scene                         # Rukususu listed on both sides
```

Run Match, wait 30 s.

```sh
ACTION='python3 scripts/pair_drive.py --ref-port <RP> --agent <SOCK> --key-drive <KD> replay-keys build/<A>/reel/event-14.json --no-setup'
# take with <SECONDS> = 24, --from 0 --to 20
```

Then close the event: `PD key enter`, 3 s apart, until `PD state --path player` shows no event on both.
`replay-keys` exits 1 when a key is more than 0.5 s late. Do not query key-drive during the replay.

### D3. handheld-fireworks (10 s)

Fixture: West Ronfaure (100), item 4169 Little Comet, as implement-0e8f-w50 (shared server, `!pos -244.4 -29.5 0.45`).
That record has no command line, so `/item "Little Comet" <me>` is UNCHECKED. Dusk or night shows the burst better.

```sh
PD chat '!pos -244.4 -29.5 0.45 100'     # wait 25 s
PD chat '!additem 4169 5'                # one per GM character; uses one stack per side
```

Run Match, wait 30 s.

```sh
ACTION='python3 scripts/pair_drive.py --ref-port <RP> --key-drive <KD> --agent <SOCK> chat "/item \"Little Comet\" <me>"'
# take with <SECONDS> = 16, --from 0 --to 14
```

`chat` sends one side after the other, so the two bursts start a little apart and each client sees both (same spot).
If that looks wrong, file one side per take with `--side ref`, then `--side kuluu`. The burst lasts about 7 to 10 s.
The Kuluu `/` line is typed into the chat box and shows briefly. Sound is not recorded.
Afterwards delete the spare fireworks: `PD chat '!exec player:delItem(4169, <count>)'`.

## Group D as run (implement-d433-w53, 2026-12-25)

- D1: `!exec player:startEvent(200)` leaves a chat line; use `!cs 200`. The event runs about 142 s with Enter every 4 s
  from 14 s, not 100 s. Do not send Enter after the event ends: it opens the chat menu and switches to tell mode.
  Poll `state --path player` and stop Enter when the event ends.
- D1: Jugner aggro kills the character during the event. Take `zone:82`, then run
  `!exec DisallowRespawn(<id>,true);DespawnMob(<id>)` for each mob within 40 yalms (17113186-17113191, 17113490 seen).
  Restore with `DisallowRespawn(<id>,false)`.
- D1: one reference recorder over a 118 s Kuluu burst gave 21 and 27 fps with stall clusters. One side at a time gave
  29.1 to 29.8 fps. Film both sides in one Vana hour, in a stable light window; dusk differs visibly.
- D2: start the reference event from the Kuluu agent route, so neither log shows a GM line:
  `!exec GetPlayerByName("<REFNAME>"):startEvent(14)`, then `!cs 14`, 0.15 s apart.
- D3: `/item "Little Comet" <me>` works on both. A full inventory makes `!additem` fail with no error: check the DB row.
  One side at a time, with both characters using the item in each run, gave 30 fps (26.6 with both recorders).

## Cleanup (every group)

```sh
python3 scripts/stop_client.py --key-drive <KD>
python3 scripts/stop_client.py --reference-port <RP>
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> lock release     # groups B, C
BEADS_ACTOR=<A> python3 scripts/lease.py release --all
BEADS_ACTOR=<A> python3 scripts/host_capacity.py release --actor <A>             # also ends the quiet hold
```

Keep the reservation between groups if you renew the quiet hold; release it at the end.

## Summary

Minutes are planning estimates for setup, one take and one retake. They are not measured.

| Shot | Group | Minutes | Open risks |
| --- | --- | --- | --- |
| west-ronfaure-walk | A | 12 (plus up to 58 waiting for 18:00) | new walk script; PCs overlap; no sound |
| spell-cast-pair | A | 15 | party, mob hold, Holy and jobs untested; Kuluu may drop a held mob from its list |
| weather-and-night | B | 10 | view direction; GM line in a log mid-take; "to night" not covered |
| kamihr-ice-cluster | B | 7 | first-person key on Full layout |
| al-zahbi-orb | B | 7 | span of the plate shot |
| trove-chest-fade | C | 25 | done: two holds; Kuluu 28.4 and 27.9 fps on a quiet host |
| jugner-s-event-200 | D | 14 | derived schedule; 110 s bursts are large |
| feiyin-event-14 | D | 8 | schedule written here; later dialog pages |
| handheld-fireworks | D | 8 | `/item` form; burst overlap |

Group totals: A 27, B 24, C 25, D 30 minutes, about 106 minutes plus launches.

Open risk for all: the named Kuluu build is a debug build. Whether it holds 24 new pictures a second at 1280x720
with `--fps-cap 60` on the quiet host is UNCHECKED until the first take.
