# Stage 38 live checks: four runsheets

Written 2026-12-26 by implement-084c-w768 from the Bead notes and stored records. Nothing here ran live.
Reference pin `4cb22de1`, game `30261102_0`, baseline profile, 1280x720.
The sheets are in risk order. Four workers can run them at the same time on one binary.

## Contents

- [Before dispatch](#before-dispatch)
- [Allocation](#allocation)
- [Common setup](#common-setup)
- [Sheet 1: sign-in, creation, Mog House](#sheet-1-sign-in-creation-mog-house)
- [Sheet 2: mounts, relayed actors, alter egos, pets](#sheet-2-mounts-relayed-actors-alter-egos-pets)
- [Sheet 3: macros and Ceizak event 36](#sheet-3-macros-and-ceizak-event-36)
- [Sheet 4: windows and the Dismount question](#sheet-4-windows-and-the-dismount-question)
- [Not covered](#not-covered)

## Before dispatch

The coordinator does these steps once. The workers run no Cargo command.

1. Merge the branch of `implement-084c-w768` into `implement-084c-stage38`.
2. Run the tests that the Bead notes list, then `cargo.py check --workspace --tests` and Clippy for the changed crates.
3. Build one `kuluu` executable. Give its path to each worker as `<BIN>`, and hold its `build:` lease.
4. Dispatch sheet 1 first. Dispatch the others when its client has drawn the character list.
   A startup crash or a shader error then costs one launch, not four.
5. Check `python3 scripts/host_capacity.py`. Four sheets need up to 4 Kuluu, 3 reference and 1 headless client at once.

## Allocation

| Sheet | Server | Characters (Kuluu / reference / other) | Zones | Launches (Kuluu + reference + headless) |
| --- | --- | --- | --- | --- |
| 1 | local slot A, `--why db` | Trialkk, then Surveythrn / none / none | lobby, 230 Mog House | 2 + 0 + 0 (one more for audio by ear) |
| 2 | local slot B, `--why db` | Trialdk / Trialdr / Trialfk | 70, 100, 102 | 1 + 1 + 1 |
| 3 | shared `xi-trial` | Trialak / Trialar / none | 102, 230, 261 | 1 + 1 + 0 |
| 4 | shared `xi-trial` | Surveysixn / Surveysixr / none | 106, 234 | 1 + 1 + 0 |

The local slots use private copies of the accounts. Sheets 3 and 4 hold account leases on the shared server.
No two sheets share an account, a server slot or a zone.

## Common setup

Replace `<A>` with the worker actor. Start every command in the worktree that has the stage 38 merge.
Prefix each launch, lease, local-server and capacity command with `BEADS_ACTOR=<A>`.

Write `build/<A>/reg.py`. It prints an account name or a credentials file path for a character. Never print the file.

```sh
mkdir -p build/<A>
BEADS_ACTOR=<A> python3 scripts/artifact_store.py evidence-dir
cat > build/<A>/reg.py <<'EOF'
import json, sys
from pathlib import Path
sys.path.insert(0, 'scripts')
from checkout_root import resolve
kind, names = sys.argv[1], sys.argv[2:]
reg = json.load(open('docs/trial-characters.json'))
root = resolve(reg['credentials_root'], Path.cwd())
for name in names:
    entry = next(a for a in reg['accounts'] if any(c['name'] == name for c in a['characters']))
    print(entry['account'] if kind == 'account' else root / entry['credentials'])
EOF
```

Below, `<CRED:Name>` is the output of `python3 build/<A>/reg.py cred Name`.
`<E>` is the directory that `evidence-dir` printed. It is in the main checkout.
Stored `artifacts/implement-...` paths are in the main checkout too: put `<MAIN>` (its root) before them in a command.

Shared server, per character (sheets 3 and 4):

```sh
BEADS_ACTOR=<A> python3 scripts/lease.py acquire --account "$(python3 build/<A>/reg.py account Trialak)" --ttl 30m --note <bead>
```

Local server (sheets 1 and 2). `<N>` and the ports come from the acquire output.

```sh
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why db --ttl 3h --note <bead>
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds <CRED:Name> "$PWD/build/<A>/name.json"
```

Kuluu launch (run in the background; read the key-drive port `<K>` and the agent socket `<SOCK>` from the log):

```sh
BEADS_ACTOR=<A> FFXI_AGENT_LISTEN=/tmp/<A>.sock python3 scripts/run-client.py --credentials <CRED> --character <Name> \
  --executable <BIN> --timing > build/<A>/kuluu.log 2>&1
```

Reference launch (run in the background; read the control port `<R>` from the log):

```sh
BEADS_ACTOR=<A> python3 scripts/run-reference.py --credentials <CRED> --character <Name> --reference-profile baseline \
  --timing --reference-root build/reference-november > build/<A>/ref.log 2>&1
```

- Add `--server-ports auth,data,view,search` to Kuluu and `--server-ports auth,data,view` to the reference on a local slot.
- Drop `--reference-root` on a host that lacks `build/reference-november`.
- Reserve first: `host_capacity.py reserve --actor <A> --pair`, or `--kind kuluu` for sheet 1. Sheet 2 adds `--kind headless`.
- `PD` below means `python3 scripts/pair_drive.py --ref-port <R> --agent /tmp/<A>.sock --key-drive <K>`.
  Without a reference, leave out `--ref-port` and pass `--side kuluu`.
- A block marked `jsonl` is a step file. Save it and run `PD script FILE`. All blocks passed `script --check`.
- Run `PD preflight --match-focal` after each paired zone-in.

End of every sheet:

```sh
python3 scripts/stop_client.py --key-drive <K>
python3 scripts/stop_client.py --reference-port <R>
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> lock release   # sheets 1 and 2
BEADS_ACTOR=<A> python3 scripts/lease.py release --all
BEADS_ACTOR=<A> python3 scripts/host_capacity.py release --actor <A>
```

Set a row with `python3 scripts/scorecard_store.py set "<scenario>" --status matched --evidence "<record and frames>"`.
A failed row keeps `different` with `--reason-class needs-fix --reason "<what differs>"`.
Write one record file, `docs/stage38-checks-sheet<n>-<A>-<date>.json`, and add notes with `bd update <id> --append-notes`.

## Sheet 1: sign-in, creation, Mog House

Beads: `kuluu-next-7m8.27.29`, `kuluu-next-7m8.27.1.9`, `kuluu-next-8lzur`, one plain character creation.
Fixture: local slot A. No reference client: the stored reference halves cover each step.
Create the credentials copies for Trialkk and Surveythrn (charid 14, owner of a Mog House with a second floor).

### 1a. Sign-in progress lines (highest risk: every session signs in)

Start the reply-delay proxy from `artifacts/implement-084c-w747/lobbybar/delay_proxy.py`. Record its PID.

```sh
echo 4 > build/<A>/delay
python3 <MAIN>/artifacts/implement-084c-w747/lobbybar/delay_proxy.py build/<A>/delay build/<A>/proxy.log \
  54320:<auth> 54321:<data> 54322:<view> 54323:<search> &
```

Launch Kuluu with `--server-ports 54320,54321,54322,54323`, `--character Nobody`, `--sound --master-volume 0.001`
and `RUST_LOG=info,audio=debug`. No character has that name, so the client stops at the character list.
Capture at once:

```sh
python3 scripts/capture_keydrive.py --port <K> --out <E>/signin --fps 8 --seconds 30
```

- Reference half: `docs/lobby-progress-bar-fill-20261226.json`, `login_character_list.steps`.
- Expected lines in order: `Setting up connection.`, `Acquiring player data.`,
  `Acquiring FINAL FANTASY XI server data.`. Expected fill of the 256 px bar: 170.67, 195.05, 219.43 px.
- Pass: the same three lines; each fill within 8 px; the box closes; the character list opens.
- Also note whether the title backdrop draws behind the box. Compare with `artifacts/implement-084c-w747/lobbybar/login_sheet.png`.
- Fail: a panic, a `wgsl` or shader error in `kuluu.log`, or no character list. Stop all sheets and report.
- Row: `Sign-in progress box: 'Setting up connection.' 14/21, 'Acquiring player data.' 16/21, server data 18/21, on the lobby replies`.

When the character list is open, `echo 0 > build/<A>/delay`. The lobby connection uses the proxy,
so end the proxy by its PID only after this client stops.

### 1b. Creation actor lighting, song and cues; one plain creation

Same launch. Choose New Character. Walk the race, face, hair and size stages with the arrow keys and Enter.

- Capture each stage with `capture_keydrive.py`. For colours, capture 80 s of the Hume male race stage at 8 fps.
  Pick the frames whose pose matches `artifacts/implement-084c-w221/ref/race-00.png`, `race-03.png` and `race-05.png`.
- Reference half: `docs/character-creation-actor-light-implement-084c-w760-20261226.json`, `computed`.
  At race-03 the reference medians are face 187 138 108, tunic 52 46 43, hair end 127 100 67.
- Pass: each median channel within 15 levels. Kuluu computed 118 91 59 for the hair, so record the exact value.
- Change the face once, and view one other race and one Galka. Pass: no load error, hair is cut out, both sides draw.
- Cues: `kuluu.log` has `audio: bgm 133 started` on the Hume male race stage. Music stops at the nation stage and on exit.
  Record every `audio:` line with its stage. The track ids are read from data only.
- Plain creation: finish name (`Runsheetsa`), world, nation and Register Yes on this local slot.
  Pass: the new character is on the list and enters its city. Check with
  `local <N> sql "SELECT charid,charname,nation FROM chars WHERE charname='Runsheetsa'"`.
- Row: `Create Character: per-stage model pose and camera`. Set matched only if colours and cues pass;
  the environment and highlight passes are a known gap, so record what a frame shows.
- Restore: none. The lock release drops the database.

### 1c. Mog House stacking (eight steps)

Stage while Surveythrn is offline. Check the safe size and free slots first, and use free slots if 60 to 65 are taken.

```sql
SELECT safe FROM char_storage WHERE charid=14;
SELECT slot,itemId FROM char_inventory WHERE charid=14 AND location=1;
UPDATE chars SET moghouse=14,pos_zone=230,pos_x=0,pos_y=0,pos_z=0 WHERE charid=14;
INSERT INTO char_inventory (charid,location,slot,itemId,quantity) VALUES (14,1,60,21,1),(14,1,61,91,1);
INSERT INTO char_inventory (charid,location,slot,itemId,quantity) VALUES (14,1,62,103,1),(14,1,63,102,1);
INSERT INTO char_inventory (charid,location,slot,itemId,quantity) VALUES (14,1,64,139,1),(14,1,65,2,1);
```

Items: Desk 21, Blue Pitcher 91, Goldfish Bowl 103, Flower Stand 102, Star Globe 139, Simple Bed 2.
Launch Kuluu with `KULUU_TRACE_OUT_IDS=0x0FA,0x0FB` and `RUST_LOG=info,map_packet=trace`.
On 2F, open Layout and use Remove All first.
Reference half: `docs/mog-house-stacking-reference-implement-084c-w764-20261226.json`, `observed` and `packets_c2s`;
frames `artifacts/implement-084c-w764/`.

| Step | Action | Pass | Frame |
| --- | --- | --- | --- |
| 1 | Place the Desk and the Bed on the floor | 0x0FA with level 0 | `m8.png` |
| 2 | Select the Blue Pitcher beside the empty desk | single green squares (96,255,96) at desk height; no blue square on the desk cells | `m8.png`, `m9.png` |
| 3 | Footprint on a free desk cell, Enter | red double squares; item drawn on the desk; packet level byte 05 | `m9.png`, `m16.png` |
| 4 | Goldfish footprint on the pitcher's cell, then place it on a free cell | grey single square, no green there | `m15.png` |
| 5 | A stackable item on open floor | red, not raised | `m17.png` |
| 6 | Star Globe half off the desk, then an item over the Bed | grey; Enter sends nothing | `m23.png`, `m50.png` |
| 7 | Rearrange the desk four cells east | the items move with it; three 0x0FA, riders first, one `datagram_sequence` | `m29.png`, `m30.png` |
| 8 | Desk menu; then Remove All; then log in again (place again first) | Remove dim and Enter inert; one 0x0FB per item in slot order; same height after relog | `m31.png`, `re0.png` to `re5.png` |

- Pass limit: same cells, colours and order. Heights agree on screen within one tenth of the desk height.
- Row: `Mog House Layout: place a furnishing on top of another one (green surface cells)`.
- Optional, same launch: the Mog Safe item detail card now uses the shared card. Capture one and attach it to `kuluu-next-zqlo.31.164`.
- Restore: none (private database).

### 1d. Audio by ear (needs a person; run last)

Unattended-unfriendly. With `--sound` at volume 1, a person checks that the race song and cues sound right
and that the volume slider changes them. No tool records audio, so the row does not depend on this step.

## Sheet 2: mounts, relayed actors, alter egos, pets

Beads: `kuluu-next-f6s0.67.86.6`, `kuluu-next-mthoy`, `kuluu-next-dwfc.7.3`, `kuluu-next-1yjl.20`, `kuluu-next-fozq`.
Fixture: local slot B. Trialdk (Kuluu), Trialdr (reference), Trialfk (headless partner).

Before any client logs in, set the pet name and restart this slot's map (`xi-local-map-1` for slot 0,
`xi-local-<N>-map-1` otherwise). Wait 60 s.

```sh
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> sql "UPDATE pet_list SET name='Carbu_ncle' WHERE petid=8"
docker restart xi-local-<N>-map-1
```

Launch both window clients with `--sound --master-volume 0.001` on Kuluu and `RUST_LOG=info,audio=info`.
Then the partner:

```sh
BEADS_ACTOR=<A> python3 scripts/headless_partner.py launch --credentials "$PWD/build/<A>/trialfk.json" --character Trialfk \
  --server-ports <auth>,<data>,<view>,<search> --socket /tmp/<A>-p.sock --executable <BIN>
```

### 2a. Relayed players still run, and a height-only report plays no walk (ordinary play first)

Zone 100. Observer is Trialdk.

```sh
PD --side kuluu chat '!pos 135.7 -50 112 100'
PD --side ref chat '!pos 140 -50 112 100'
python3 scripts/headless_partner.py send --socket /tmp/<A>-p.sock --chat '!pos 135.7 -50 118 100' --read 3
python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock start --ids 46,51 --capacity 20000
PD --side ref key numpad8 --hold 2
python3 scripts/headless_partner.py send --socket /tmp/<A>-p.sock --chat '!exec player:setPos(135.7,-50.3,118)' --read 3
python3 scripts/headless_partner.py send --socket /tmp/<A>-p.sock --chat '!exec player:setPos(135.7,-50,118)' --read 3
```

Send the two `setPos` lines four times each (eight height changes), then:

```sh
python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock read --out <E>/height.json
python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock stop
```

- Trialdr is id 46 and Trialfk is id 51.
- Reference half: `docs/play-sequence-animation-paired-implement-084c-w746-20261226.json`, `height_only_report`.
- Pass: id 46 plays `run0` while the reference walks forward. Id 51 has no `wlk0` start at 8 of 8 changes,
  and its drawn height follows. The `entities` query shows the new height.
- Fail: any `wlk0` start on 51, or no `run0` on 46.
- Row: `Standing relayed player whose position report changes only height plays no walk clip`.
- Stop the walk keys, then move on. No restore.

### 2b. Chocobo and raptor riders (paired, live reference)

Zone 102. The stored stills used a Hume, so this launch's reference frames are the pair for the Galka.

```sh
PD --side kuluu chat '!exec player:setPos(-559,0,680,192)'
PD --side ref chat '!exec player:setPos(-559,0,685,192)'
PD --side ref chat '!chocobo'
PD preflight --match-focal
PD capture --out <E>/seat --name remote-ref-rider
```

Swap the two roles and capture `remote-kuluu-rider` (the other rider at z 685, observer at z 680).
Then each client mounts alone at (-559,0,680): capture `own`. Then, while mounted:

```sh
PD key numpad8 --hold 1
PD capture --out <E>/seat --name run
```

Dismount with `PD slash '/dismount'`, then repeat remote and own with `!mount 2` (raptor) in place of `!chocobo`.

- Reference half: this launch, plus `docs/chocobo-rider-seat-observations-implement-084c-w761-20261226.json`
  and `artifacts/implement-084c-w761/i4/` (Hume: name rows 62 to 71, head top 131 to 132).
- Pass: rider head top within 2 px (remote, 5 yalms) and 4 px (own) of the reference frame.
  Nameplate rows equal within 2 px. The hip stays on the saddle while running.
- For numbers, `motion_trace.py reference --port <R> install --ids 0 --joints 2` reads the hip joint.
- Row to move: `Chocobo rider seat height on the chocobo (local and remote)`.
- Matched rows at risk. Compare the same frames and reopen one that fails:
  `Chocobo rider nameplate height, remote and own, at a matched camera`;
  `Own nameplate while mounted: height on screen at a matched camera`;
  `Mounted start, stop and repeated taps: rider and chocobo poses`;
  `Mount: chocobo model and riding pose`; `Raptor mount model and rider appearance`;
  `Another player riding a Raptor: remote mount model`.
- `Chocobo race scene: riders sit on their chocobos`: `PD chat '!zone 70'`, wait, `PD chat '!cs 210'`.
  Compare with `artifacts/implement-084c-w696/`.
- `kuluu-next-dwfc.7.3` needs no other step: its row is matched and it closes when stage 38 is on the hub.
- Restore: `/dismount` on both.

### 2c. Alter egos: /hidetrust, /ignoretrust, /battlebgm (live reference)

```sh
PD chat '!zone 100'
PD chat '!pos -300 -20 -214 100'
PD chat '!addspell 896'
PD slash '/ma "Shantotto" <me>'
PD --side ref slash '/targetnpc'
PD capture --out <E>/trust --name before
```

- `/hidetrust on`, then capture `hidden`, then `/hidetrust off`.
- `/ignoretrust on`, then from no target press `PD key Tab` 6 times and read `PD state --path target` after each. Then off.
- Target the other player's alter ego (Tab, option off), then `/hidetrust on`. Read `PD state --path target`
  and `PD state --path lock_on` on both. The reference result for an existing target is not observed yet:
  record it, and file a difference.
- Kuluu only, if the binary has `enhanced-targetname`: `//targetname Shantotto` must take your own with the option on.
- Reference half: `artifacts/implement-084c-w762/hidetrust-on/pair_ref.png`, `tab-notrust.png`, and this launch.
- Pass: each client stops drawing only the other player's alter ego. The Tab cycles hold the same actors.
- Rows: `/hidetrust on: another player's alter ego, West Ronfaure`;
  `/ignoretrust on: Tab target cycle past another player's alter ego`.
- `/battlebgm on` (self only) with a party of Trialdk and Trialfk: the partner engages a mob, Trialdk stays idle.
  Pass: no `audio: bgm` change on Kuluu with the option on, and a change with `/battlebgm off`.
  The reference half for self-only mode is not stored. It needs the instrumented silent reference
  (`FFXI_SOUND_LOG=1`); record `unverified` when this host has none.
- Restore: dismiss the alter egos, all options off.

### 2d. Pet name and Wide Scan name (stored halves)

```sh
PD --side kuluu chat '!changejob SMN 75'
PD --side kuluu chat '!addspell 296'
PD --side kuluu slash '/ma "Carbuncle" <me>'
PD --side kuluu state --scene
PD --side kuluu capture --out <E>/pet --name summon
```

Take the pet `id` and `targid` (id low 12 bits), and the owner `targid`, from the scene state. Then:

```sh
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> render ballista-0x067-flammeflg-remote-set \
  --set 4:u16=0x0503 --set 6:u16=<pet targid> --set 8:u32=<pet id> --set 12:u16=<owner targid> \
  --set 20:cstr=Re_named --name pet-rename
PD --side kuluu chat '!inject synthetic/pet-rename.bin'
PD --side kuluu capture --out <E>/pet --name rename --expect-change
```

For Wide Scan, write `build/<A>/ws.py`:

```python
import sys
from pathlib import Path
sys.path.insert(0, 'scripts')
import synthetic_provider as s

slot, act = int(sys.argv[1]), int(sys.argv[2])
out = Path.home() / ('kuluu-local-server' + (f'-{slot}' if slot else '')) / 'packets'


def put(name, size, opcode, fields):
    out.joinpath(name).write_bytes(s.injection_file(s.encode_packet({'size': size, 'opcode': opcode, 'fields': fields})))
    print(f'!inject synthetic/{name}')


def f(offset, kind, value):
    return {'offset': offset, 'type': kind, 'name': str(offset), 'value': value}


put('ws0.bin', 8, '0x0F6', [f(4, 'u8', 1)])
put('ws1.bin', 28, '0x0F4', [f(4, 'u32', act | 1 << 16 | 2 << 24), f(8, 'i16', 10), f(10, 'i16', 5), f(12, 'cstr', 'Scan_Mob')])
put('ws2.bin', 8, '0x0F6', [f(4, 'u8', 2)])
```

`<act>` is the targid of a Forest Hare in zone 100. Run `python3 build/<A>/ws.py <N> <act>`.
Open Map, Wide Scan on Kuluu (the job can need `!changejob RNG 75`), then send the three lines 2 s apart.

- Reference half: `docs/pet-and-wide-scan-name-observation-20261226.json`, `observations`;
  `artifacts/implement-084c-w756/pettgt_ref.png`, `rename_ref.png`, `widescan_ref_sname_ignored.png`.
- Pass: nameplate, target box and pet gauge read `Carbu_ncle`, then `Re_named`. The Wide Scan row reads `Forest Hare`.
- Rows: `Pet name with an underscore after pet sync and rename (s2c 0x067 and 0x068): text on nameplate, target box and pet gauge`;
  `Wide Scan list name for an entry whose 0x0F4 sName has an underscore`.
- Restore: none (private database).

Also end the partner: `python3 scripts/headless_partner.py stop --socket /tmp/<A>-p.sock`.

## Sheet 3: macros and Ceizak event 36

Beads: `kuluu-next-zdd.20`, `kuluu-next-f6s0.67.86.9`.
Fixture: shared server. Trialak (Kuluu, charid 41) and Trialar (reference, charid 40), both leased.
Macros are client files. Seed a private USER folder from `artifacts/implement-084c-w768/macro-fixture/`
(Ctrl1 SixLine, Ctrl2 Wait with three `/echo A*` and `/wait 5`, Ctrl3 `/echo Q1`, Ctrl4 Cur4):

```sh
mkdir -p build/<A>/kuser/29 && cp <MAIN>/artifacts/implement-084c-w768/macro-fixture/kuser-29/mcr* build/<A>/kuser/29/
```

Add `--user-dir "$PWD/build/<A>/kuser"` to the Kuluu launch. Start the reference only for step 3f.
Record each character's position first with `PD state --path player`.
Reference half for 3a to 3e: `docs/macro-palette-event-chocobo-paired-implement-084c-w761-20261226.json`,
`cases`, `follow_up_readings`, `set_view_cell_size`; frames `artifacts/implement-084c-w761/`.

### 3a. A running macro (ordinary play first)

```sh
PD --side kuluu chat '!zone 230'
```

```jsonl
{"do":"hold","mods":["ctrl"],"side":"kuluu"}
{"do":"key","keys":["2"],"side":"kuluu"}
{"do":"release"}
{"do":"sleep","s":0.5}
{"do":"chat","line":"!cs 862","side":"kuluu"}
{"do":"sleep","s":14}
{"do":"state","path":"chat","side":"kuluu"}
{"do":"capture","name":"wait-in-menu","out":"<E>/macro","side":"kuluu"}
```

- Pass: `A1`, `A2` and `A3` print at their waits while the choice menu is open (`i3/ev_ref.png`).
- Then choose the menu's last row or press Escape to end the event.
- Row: `Macro running when an event dialogue opens: its later lines still run at their waits`.
- Regression: in zone 102, Ctrl+2 then `!cs 205`; lines still print during the opening camera.

### 3b. Key repeat and a line that opens a window

First show that a held key repeats here: hold Ctrl, then `{"do":"key","keys":["Right"],"hold":2.0}`.
The cursor must move more than once; else record the repeat check as void (the unit test covers it).

```jsonl
{"do":"hold","mods":["ctrl"],"side":"kuluu"}
{"do":"key","keys":["3"],"hold":2.0,"side":"kuluu"}
{"do":"release"}
{"do":"sleep","s":2}
{"do":"state","path":"chat","side":"kuluu"}
```

- Pass: one `Q1` line.
- In Macros, Edit Macros, give Ctrl5 the lines `/echo a`, `/wait 4`, `/map`, `/echo b`. Run it.
  Pass: the map opens and `b` still prints.
- No scorecard row. Record both on the Bead.

### 3c. Held palette: Enter and cursor memory

```jsonl
{"do":"hold","mods":["ctrl"],"side":"kuluu"}
{"do":"key","keys":["Right","Right","Enter"],"side":"kuluu"}
{"do":"capture","name":"after-enter","out":"<E>/macro","side":"kuluu"}
{"do":"key","keys":["Right","Right","Right","Right","Right","Right"],"side":"kuluu"}
{"do":"release"}
{"do":"hold","mods":["ctrl"],"side":"kuluu"}
{"do":"capture","name":"rehold-ctrl","out":"<E>/macro","side":"kuluu"}
{"do":"release"}
{"do":"hold","mods":["alt"],"side":"kuluu"}
{"do":"key","keys":["Right","Right"],"side":"kuluu"}
{"do":"release"}
{"do":"hold","mods":["ctrl"],"side":"kuluu"}
{"do":"release"}
{"do":"hold","mods":["alt"],"side":"kuluu"}
{"do":"capture","name":"rehold-alt","out":"<E>/macro","side":"kuluu"}
{"do":"release"}
```

- Pass: Enter on button 3 prints `Q1` and the palette stays. Enter on an empty button prints nothing.
  Ctrl reopens on button 9 and Alt on button 3 (`i1/after-enter_ref.png`, `rehold-ctrl_ref.png`, `rehold-alt2_ref.png`).
- Rows: `Held macro palette: Enter runs the button under the cursor`;
  `Held macro palette: the Ctrl and Alt rows each keep their cursor across holds`.

### 3d. Edit window: Prev, Next, reopen

Open the root menu, run `PD --side kuluu menu-seek Macros`, Enter, choose Edit Macro, then Enter on Ctrl1.
Move the cursor to Next and press Enter until it stops. Then Prev until it stops. Name the button `Alt0` on one step.
`PD --side kuluu golden menu-nov-l2-macros-edit-w439 --check` checks the menu state at the grid.

- Pass: Next walks Ctrl1 to Ctrl0 then Alt1 to Alt0 and stops; the cursor stays on Next; Prev stops at Ctrl1;
  a typed name is kept; the grid cursor follows (`i1/next-enter_ref.png`, `n20_ref.png`, `again0_ref.png`).
- Leave with the cursor on Next and reopen: it opens on Next.
- In the grid, Options, Copy on Ctrl1, Paste on Alt1, close to the world, reopen: the Options box starts on Copy
  (`i2/reopen-optrow_ref.png`).
- Rows: `Edit Macros window: Enter on Prev and Next steps to the neighbouring button and stops at Ctrl1 and Alt0`;
  `Edit Macros window: reopens with the cursor on its last field`;
  `Edit Macros grid: the Options box of a reopened editor starts on Copy`.

### 3e. Set view cell size

Open Edit Macros to the set view and capture it. Macro Palette Size stays Full.

- Pass: cells 72 to 88 px wide at a pitch of 78 to 95 px (reference 80 at 86), and `SixLine` is whole (`i1/ed_ref.png`).
  Set Compact once and confirm that the cells shrink; then set Full again.
- Row: `Edit Macros set view: grid panel and macro cell size`.

### 3f. Ceizak event 36, actor 17846783 (paired, about 9 minutes)

Launch the reference (Trialar). Start the traces, then the replay. Use `--anchor mark`.

```sh
python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock start --ids 17846783 --capacity 65536
python3 scripts/pair_drive.py --ref-port <R> --agent /tmp/<A>.sock --key-drive <K> \
  replay-keys docs/trial-goldens/event-36-ceizak-keys.json --anchor mark > build/<A>/replay.log 2>&1 &
python3 scripts/wait_for.py --sleep 170
python3 scripts/wait_for.py --sleep 80
python3 scripts/motion_trace.py reference --port <R> install --ids 17846783 --max 8192
```

The reference ring holds 273 s at 30 FPS. Read it at about 360 s after the first message:

```sh
python3 scripts/motion_trace.py reference --port <R> read --out <E>/ev36-ref.json
python3 scripts/motion_trace.py reference --port <R> remove
python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock read --out <E>/ev36-kuluu.json
python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock stop
```

- Reference half: `docs/event36-op4a-turn-step-reference-implement-084c-w759-20261226.json`, `answer`, and this launch.
- Pass: from 290 to 320 s after the first message, both show `dft0` on slot 0 until the walk near 311.5 s.
  No `wlk0` turn step and no `idl0` pose in Kuluu. The turn is eased, not a snap.
- Row: `Event actor clip sequences: Ceizak event 36, actors 17846780 to 17846787`.
  Other differences are listed in `docs/event36-paired-20fps-equal-start-implement-084c-w759-20261226.json`
  (`clip_sequences`). Keep the row `different` and update its reason unless the trace shows all of them equal.
- Restore: `!zone 230` and the recorded positions.

## Sheet 4: windows and the Dismount question

Beads: `kuluu-next-zqlo.31.163`, `.164`, `.165`, `.166`, `.168`, and the Dismount answers (noted on `.166`).
Fixture: shared server. Surveysixn (Kuluu) and Surveysixr (reference), both leased.
Kuluu only for 4a to 4e: the stored frames are the reference half. Record the job and position first.

```sh
PD --side kuluu state --path player
PD --side kuluu chat '!zone 234'
PD --side kuluu chat '!additem 16385'
```

Use the menu key `-`, then `PD --side kuluu menu-seek <label>` for root rows. Capture each window with
`PD --side kuluu capture --out <E>/ui --name <name>`. Measure with
`python3 scripts/ink_metrics.py FRAME --crop x0,y0,x1,y1 --ref REF --ref-crop x0,y0,x1,y1`.
Never answer Yes to a bid, a purchase or a sale.

### 4a. Auction (money flow)

`!gotoname Auction_Counter`, open it, capture the root; Bid, Weapons, Hand-to-Hand, capture the list;
open Cesti, capture the item menu and detail; choose Bid, enter 1, capture the confirm, then Escape.
Sell, pick the added Cesti, capture the detail, then Escape.

| Check | Reference frame | Pass | Row |
| --- | --- | --- | --- |
| Dock and confirm rows are pills | `artifacts/implement-084c-w575/h11_ref.png`, `h13_ref.png` | same rows, pill chrome | `Auction dock and confirm rows draw pills` |
| Item detail card | `h13_ref.png` | height 78 to 96 px (ref 87); detail line 208 to 254 px wide (ref 231); position within 4 px; same card on Sell | `Auction item detail card: size, text and icon layout` |
| List geometry | `h13_ref.png`, `h4_ref.png` | row pitch 16.2 to 19.8 px (ref 18); panel near x16..382 y48..236, width and height 0.9 to 1.1, origin within 4 px | `Auction Bid item list: row pitch and panel size` |

The reference list has a scroll bar that Kuluu lacks. Note it; it is not part of these rows.

### 4b. Shop and own bazaar

`!gotoname Boytz`, talk. Capture the Buy/Sell picker, the Buy list and its answers, and the Sell list.

- Reference: `artifacts/implement-084c-w749/rshop_ref.png`, `rshopbuy_ref.png`.
- Pass: the picker and the answers are pills. Row: `Shop Buy/Sell picker and Buy answers draw pills`.
- Open the root menu row Bazaar on your own character. Capture the side rows and the Sell answers
  (set a price on the Cesti, then cancel).
- Reference: `artifacts/implement-084c-w749/rbazaar_ref.png`. Row: `Own bazaar side rows and Sell answers draw pills`.

### 4c. Key Items and Emote List

- Key Items: open the category and then the list. Emote List: Communication, Emote List.
- Reference: `artifacts/implement-084c-w749/rkeycat_ref.png`, `rkeyitems_ref.png`, `remote_ref.png`.
- Pass: the cursor row has pink text and no bar. The italic face is out of scope (`kuluu-next-zqlo.31.167`).
- Row: `Key Items and Emote List cursor: pink text and no bar`.

### 4d. Cursor band: Wide Scan, Search area, Linkshell

- Map, Wide Scan (use `!changejob RNG 75`, restore the recorded job after). Then the Search window's area list.
- Reference: `artifacts/implement-084c-w749/rwidescan_ref.png`, `rsearcharea_ref.png`,
  `artifacts/implement-084c-w109/linkshell-ref-list.png`.
- Pass: a dim red-brown translucent band with pale text, not a saturated orange pill. Band colour within
  25 levels per channel over a similar backdrop. Also glance at Search party and a party member list: they share the band.
- Row: `Menu list cursor bar colour in Wide Scan, Search area and Linkshell lists`.

### 4e. Linkshell rows

Open Linkshell and its member or item list.

- Reference: `artifacts/implement-084c-w109/linkshell-ref-list.png`.
- Pass: row pitch 16.2 to 19.8 px (ref 18), text cap height 0.9 to 1.1 (use `ink_metrics.py`), columns within 4 px,
  name in the menu face.
- Row: `Linkshell list: row pitch, text size and name face`.

### 4f. Dismount question (live reference; run last)

Launch Surveysixr. Both: `!zone 106`, `!chocobo`. Open Commands (`PD key subtract`), go to Dismount, Enter.

```sh
PD chat '!zone 106'
PD chat '!chocobo'
PD key subtract
PD menu-goto Dismount
PD key Enter
PD capture --out <E>/ui --name dismount
```

- Reference half: none stored. This capture is it; add it with `python3 scripts/reference_frames.py add`.
- Pass: Kuluu draws the question and the Yes/No answers as the reference does (pill or plain, cursor mark).
  Choose No on both.
- Row: none yet. Add `Dismount question: Yes and No answer rows` with `--add`, family `ui`.
- Restore: `/dismount` on both, `!delitem 16385` on Surveysixn (skip it if it held a Cesti before),
  the recorded job and positions.

## Not covered

- The render walk (`implement-084c-w735` plans it).
- `/ignorepet`: a second player's pet despawned the first in the last trial. No paired fixture is known.
  The unit tests cover the selection rule.
- `/blockhelp` menu Call for Help refusal: not implemented.
- `kuluu-next-f6s0.31.18`: paired already; it closes when stage 38 is on the hub.
- `SelectPlaced` without an object cursor still shows Remove bright on a carrying furnishing.
  The session has no furnishing table. The keyboard route with a cursor sends the right flag.
- Lobby `20/21` and full bar steps are not drawn.
