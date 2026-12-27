# Stage 39 live checks: five runsheets

Written 2026-12-27 by implement-084c-w805 from the Bead notes and stored records. Nothing here ran live.
Reference pin `4cb22de1`, game `30261102_0`, baseline profile, 1280x720.
Each sheet is one session. The cases that can block landing come first in each sheet, and sheet 1 goes first.

## Contents

- [Before dispatch](#before-dispatch)
- [Allocation](#allocation)
- [Common setup](#common-setup)
- [Sheet 1: sign-in, creation, private-hold cases](#sheet-1-sign-in-creation-private-hold-cases)
- [Sheet 2: combat, movement, mounts](#sheet-2-combat-movement-mounts)
- [Sheet 3: events, event windows, macros](#sheet-3-events-event-windows-macros)
- [Sheet 4: towns: windows, targeting, map, camera](#sheet-4-towns-windows-targeting-map-camera)
- [Sheet 5: world render, weather, Mog Garden](#sheet-5-world-render-weather-mog-garden)
- [Cases that need a quiet host](#cases-that-need-a-quiet-host)
- [Cases that need focus or a person](#cases-that-need-focus-or-a-person)
- [Cases that no fixture can produce yet](#cases-that-no-fixture-can-produce-yet)
- [Beads in the range with no case](#beads-in-the-range-with-no-case)
- [Notes that disagree](#notes-that-disagree)

## Before dispatch

The coordinator does these steps once. The workers run no Cargo command.

1. Merge this runsheet's branch into `implement-084c-stage39`.
2. Run the tests that the Bead notes list, then `cargo.py check --workspace --tests`, Clippy and the wasm viewer build.
   Much of stage 39 was committed uncompiled.
3. Build one `kuluu` executable. Give its path to each worker as `<BIN>`, and hold its `build:` lease.
4. Keep `build/implement-084c-stage38/bin/kuluu-fec83f0f7`. Sheet 5 and the quiet-host list use it as `<OLD>`.
5. Dispatch sheet 1. Dispatch the others after case 1.1 passes.
6. Check `python3 scripts/host_capacity.py`. All five sheets at once need 5 Kuluu, up to 5 reference and 1 headless client.

## Allocation

| Sheet | Server | Characters (Kuluu / reference / other) | Zones | Cases |
| --- | --- | --- | --- | --- |
| 1 | local A, `--why overlay` | Trialkk and Surveythrn / Surveythrr / Shadenative, Shadecheck | lobby, 230, 231, 236, 100 | 8 |
| 2 | local B, `--why restart --zones 100,102,173` | Trialdk / Trialdr / Trialfk | 100, 102, 173 | 10 |
| 3 | shared `xi-trial` | Trialak / Trialar / none | 102, 230, 231, 261, 284 | 6 |
| 4 | shared `xi-trial` | Surveysixn / Surveysixr / none | 106, 230, 231, 234, 248 | 10 |
| 5 | local C, `--why inject --full` | Surveyfivn and Shadenative / Surveyfivr and Shadecheck / none | 100, 103, 104, 118, 125, 151, 260, 280 | 7 |

Sheets 1 and 5 both use the Shade pair, each on a private database copy. Sheets 3 and 4 hold account leases.

## Common setup

Replace `<A>` with the worker actor. Start every command in a worktree that has the stage 39 merge.
Prefix each launch, lease, local-server and capacity command with `BEADS_ACTOR=<A>`.

The setup is that of [the stage 38 runsheets](stage38-runsheets-implement-084c-w768-20261226.md#common-setup):
`build/<A>/reg.py` for `<CRED:Name>`, the launch lines, and the end-of-sheet block. In short:

```sh
BEADS_ACTOR=<A> python3 scripts/host_capacity.py reserve --actor <A> --pair
BEADS_ACTOR=<A> python3 scripts/lease.py acquire --account <account> --ttl 30m --note <bead>
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why <why> --from trial --ttl 3h --note <bead>
BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local <N> creds <CRED:Name> "$PWD/build/<A>/name.json"
BEADS_ACTOR=<A> FFXI_AGENT_LISTEN=/tmp/<A>.sock python3 scripts/run-client.py --credentials <CRED> --character <Name> \
  --executable <BIN> --timing > build/<A>/kuluu.log 2>&1
BEADS_ACTOR=<A> python3 scripts/run-reference.py --credentials <CRED> --character <Name> --reference-profile baseline \
  --timing --reference-root build/reference-november > build/<A>/ref.log 2>&1
```

- On a local slot add `--server-ports auth,data,view,search` to Kuluu and `--server-ports auth,data,view` to the reference.
- `PD` means `python3 scripts/pair_drive.py --ref-port <R> --agent /tmp/<A>.sock --key-drive <K>`.
  Without a reference, leave out `--ref-port` and pass `--side kuluu`. Run `PD preflight --match-focal` after a paired zone-in.
- A golden check is `PD --side kuluu golden <name> --check`. It exits 6 on a difference.
- `<M>` is the main checkout root. Stored `artifacts/...` paths are there. `<E>` is what `artifact_store.py evidence-dir` prints.
- `Kuluu only` means that the reference half is stored. `paired` means that it is not, so launch the reference.
- A launch with no reference case can skip the reference until the first paired case.
- Write one record, `docs/stage39-checks-sheet<n>-<A>-<date>.json`. Score rows with `scripts/scorecard_store.py set`.
  A failed row keeps `different` with `--reason-class needs-fix --reason "<what differs>"`.
- End: `stop_client.py --key-drive <K>`, `stop_client.py --reference-port <R>`,
  `headless_partner.py stop --socket /tmp/<A>-p.sock`, `local <N> lock release`, `lease.py release --all`,
  `host_capacity.py release --actor <A>`.
- Tolerance where a case gives none: same content, order and placement; sizes within 0.9 to 1.1 of the reference.

## Sheet 1: sign-in, creation, private-hold cases

`local any lock acquire --why overlay --from trial`. The hold stages the overlays and takes database edits.
Restore: none. The release drops the database.

### Smoke

Launch Kuluu with `--character Nobody`. The character list must open with no panic and no `wgsl` or shader error.
If it fails, stop every sheet and report.

### 1.1 Sign-in progress lines with a delay proxy

`kuluu-next-7m8.27.29`, row `Sign-in progress box: 'Setting up connection.' 14/21, 'Acquiring player data.' 16/21, server data 18/21, on the lobby replies`. `Kuluu only`.

```sh
echo 4 > build/<A>/delay
python3 <M>/artifacts/implement-084c-w747/lobbybar/delay_proxy.py build/<A>/delay build/<A>/proxy.log \
  54320:<auth> 54321:<data> 54322:<view> 54323:<search> &
```

- Launch with `--server-ports 54320,54321,54322,54323 --character Nobody`. Then run at once
  `python3 scripts/capture_keydrive.py --port <K> --out <E>/signin --fps 8 --seconds 40`.
- Expected lines, in order: `Setting up connection.`, `Acquiring player data.`, `Acquiring FINAL FANTASY XI server data.`
  The bar fill is 170.67, 195.05 and 219.43 px of 256, each within 8 px. With 4 s replies, 16/21 holds about 8 s and 18/21 about 4 s.
- Stage 38 never showed the third line. The sign-in now sends 0x1F, 0xA1 and 0x24, and waits for 0x23.
- Reference half: `docs/lobby-progress-bar-fill-20261226.json` (`login_character_list.steps`, `login_step_requests`).
- After the list opens, `echo 0 > build/<A>/delay`. End the proxy by its PID after this client stops.

### 1.2 Headless login

Same Bead. `Kuluu only`. The request order changed, and 0x24 is now required.

```sh
BEADS_ACTOR=<A> python3 scripts/headless_partner.py launch --credentials "$PWD/build/<A>/trialkk.json" --character Trialkk \
  --server-ports <auth>,<data>,<view>,<search> --socket /tmp/<A>-p.sock --executable <BIN>
python3 scripts/headless_partner.py send --socket /tmp/<A>-p.sock --chat '!pos 0 0 0 230' --read 5
python3 scripts/headless_partner.py stop --socket /tmp/<A>-p.sock
```

- Pass: the partner reaches zone-in and the GM line gets a reply. No lobby error in its output.

### 1.3 Return to the character list after logout

Same Bead. `Kuluu only`. Log in as Trialkk in the window client, then `PD --side kuluu slash '/logout'`.

- Pass: after the countdown the character list opens again with all characters, and a second login reaches the zone.

### 1.4 Character creation, and Escape back to the title

`kuluu-next-tjnb8`, row `Create Character: Escape from the race stage to the title menu stops the race movie and its song`. `kuluu-next-7m8.27.1.9`, row `Create Character: per-stage model pose and camera`. `Kuluu only`.

- Launch with `--sound --master-volume 0.001` and `RUST_LOG=info,audio=debug`. New Character, stop at the race stage, press Escape.
  Pass: the title menu draws with no race movie, and the log stops `bgm 133`.
- New Character again. Finish name `Runsheetsb`, world, nation, Register Yes. Pass: it is on the list and enters its city.
  `local <N> sql "SELECT charid,charname,nation FROM chars WHERE charname='Runsheetsb'"` shows one row.
- Race-03 colours matched on stage 38 within 8 levels. Re-check only the Hume male race stage against
  `artifacts/implement-084c-w221/ref/race-03.png`. The other races at equal movie times stay open and need a reference capture.

### 1.5 Mog Safe title with a two-digit count

`kuluu-next-0ox52`, row `Mog House Layout list title with a two-digit count (10 or more furnishings)`. `paired`. Character Surveythrn (charid 14) and Surveythrr, in the Mog House, zone 230.

- While offline, put 11 furnishings in the safe (`location=1`, free slots), as in stage 38 case 1c.
  Items 21, 91, 103, 102, 139 and 2 can repeat. Set `moghouse=14,pos_zone=230` in `chars`.
- Open Layout at Mog Safe in both clients. Capture the help bar for 5 s with `capture_keydrive.py --fps 8 --seconds 5`.
- Pass: `Mog Safe` is whole beside `11/50` and does not scroll. If the reference scrolls it, record that instead.
- No stored frame has a two-digit count. `artifacts/implement-084c-w87/items_ref.png` shows only the counter position.

### 1.6 Auction Bid confirm (needs a listing)

`kuluu-next-zqlo.31.163`, row `Auction dock and confirm rows draw pills`. `Kuluu only`. Surveythrn.

- `local <N> sql "INSERT INTO auction_house (itemid,stack,seller,seller_name,date,price) VALUES (16385,0,13,'Surveythrr',UNIX_TIMESTAMP(),1)"`
- `!gotoname Auction_Counter`, open it, Bid, Weapons, Hand-to-Hand, Cesti, Bid, price 1. Capture the confirm. Answer No.
- Pass: pill rows as in `artifacts/implement-084c-w575/h11_ref.png`. The dock and Sell halves already matched.

### 1.7 Phantom Gems query title colour

`kuluu-next-f6s0.27.100`, row `Event query title: a key item name draws in the key item colour (Phantom Gems confirmation, synthetic provider)`. `Kuluu only`. Synthetic provider.

```
!pos 27.7 -0.199 88.35 231
!exec player:setLocalVar('synP0',7)
!exec player:setLocalVar('synP1',3)
```

- `PD --side kuluu slash '/target "Phantom gems Box"'`, Enter to talk, then Enter on row 0. Capture the `Receive the ...?` query.
- Pass: the key item name in the title is in the key item colour, without its article, as in `artifacts/survey-b64a-w15/E1-confirm_ref.png`.
- Answer No, then Escape. Full step file: `docs/runsheet-scripts/npc-event-overlays-E-phantom-gems-survey-b64a-w3.jsonl`.

### 1.8 Ancestry Moogle exit

`kuluu-next-w97nj`, row `Ancestry Moogle exit: own model keeps the previewed appearance briefly after the fade in`. `Kuluu only`. Shadenative. Zone 236.

```
!exec player:setPos(53.2,8.5,-222.8,128,236)
!exec player:setLocalVar('synS',4)
```

- Talk to the Ancestry Moogle, preview another look, choose Exit. Capture 25 s at 4 fps from the Exit key.
- Pass: the own model changes back 14.1 to 17.3 s after Exit (reference 15.78 and 15.65 s, 10 percent).
  Stage 38 already held this fix unchecked.
- Reference half: `docs/ancestry-moogle-exit-model-trigger-implement-084c-w765-20261226.json`.
- Golden after the change back: `PD --side kuluu golden ancestry-moogle-832-exit-restore-look --check`.

## Sheet 2: combat, movement, mounts

`local any lock acquire --why restart --zones 100,102,173 --from trial`. Before any login:
`local <N> synmob --zone 100 --model 376`. Trialdk (Kuluu), Trialdr (reference), Trialfk (headless), all leased to this slot.
Restore: none (private database). Spawn with `!synmob hold`; despawn with `!synmob off`.

### Smoke

`!zone 100`, run 5 yalms, `!synmob`, `/attack <t>`, one swing by each side, `!synmob off`, `!zone 173`, `!zone 100`.
Pass: no crash, the mob draws, both clients see damage lines.

### 2.1 Spell kill: one collapse

`kuluu-next-gyh8.4.1`, row `Death collapse on a spell kill: one collapse, held until the spell routine ends`. `Kuluu only`.

```
!changejob RDM 75
!addspell 159
!synmob
!exec target:setHP(1)
/ma "Stone" <t>
```

- Record `python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock start --ids <mob> --capacity 20000` across the cast.
- Pass: the mob collapses once, when the spell effect lands. It does not stand up and fall again.
- Then: `!addspell 1`, Cure the partner, and kill a mob by melee. It must collapse at once.
  Then `!changejob BLM 75`, `!addspell 189`, and a Stonega kill of two mobs: each collapses once.
- Reference half: `artifacts/survey-b64a-w10/death/` (`spell1-ref-tap.json`, `spell2-ref-motion.json`).

### 2.2 Own weapon draw waits for the server status

`kuluu-next-f6s0.67.86.7`, row `Delay from a command to the own character's engage and cast clip`. `Kuluu only`.

- Five engages with `/attack <t>`, each then `/attack off`. Launch with `RUST_LOG=info,map_packet=trace`.
  Trace the own id (47) with `motion_trace.py`. Use the timing method of `docs/solo-combat-paired-observations-survey-b64a-w10-20261226.json`.
- Pass for the fix: first `ink0` is never before the s2c 0x037 with status 1. Stage 38 read -2.06 to +0.05 s.
- Row: reference 0.09 to 0.71 s, median 0.62 (13 engages). Set matched only if the Kuluu median is 0.56 to 0.68 s.
  If it draws on receipt of 0x037, keep `different` and record the median.

### 2.3 Flinch clip, heading and reaction level 0

`kuluu-next-dwfc.7.4`, rows `Flinch motion on a PC and a monster hit from front and back, while idle and while casting or swinging: clip and admission` and `Knockback and stand-up motion clips when knocked back from front and from behind`. `Kuluu only`.

```
!synmob hold
!exec target:useMobAbility(424, player)
```

- Stand with the mob behind you. Trace your own id. Pass: `bb00`/`bb10`, and your heading is the same before and after.
  Mob ahead: `bf00`/`bf10`. Shove 1.395 to 1.406 y in 0.55 to 0.96 s.
- A hit of 3 points (`!exec target:setDamage(1)`, or a high-defence job) from behind: no `dbi6`.
  A heavy hit from behind: `dbi6` plays.
- Draw-in: `!exec target:drawIn(player,0,0)` from 8 y. Pass: you move 8.000 y in one sample. Record the input lock
  (`kuluu-next-dwfc.7.10`; no row).
- Reference half: `docs/knockback-self-heading-paired-observations-20261226.json`,
  `artifacts/implement-084c-w775/rear_ref2.json`, `kb_rear_ref_reftr.json`.

### 2.4 Flinch strength by hit size

`kuluu-next-2sv12`, row `Flinch strength on a player by hit size: how far a light, medium and heavy hit moves the body`. `paired`.

- `!synmob hold`, then `!exec target:setDamage(30)`, later `(480)` and `(900)`. Let the mob hit each character.
  Capture each hit with `capture_keydrive.py --burst` (Kuluu launched with `--fps-cap 60`) and `burst_capture.py`.
- Pass: a hit of 1 to 9 percent of HP barely moves the body in both clients, and a heavy hit moves it fully.
  Reference joint 5: 7.8 deg light, 17.6 deg medium, 33.5 deg heavy (`artifacts/implement-084c-w790/flinch_{30,480,900}.json`).
  Kuluu has no joint readout, so score from frames: displacement ratio within 0.9 to 1.1.

### 2.5 `/attack <st>`

`kuluu-next-hzud1`, row `/attack <st> while not engaged opens the sub-target cursor`. `Kuluu only`. Zone 173.

- Not engaged, `PD --side kuluu slash '/attack <st>'` with no target, then with the partner targeted. Enter, then repeat and Escape.
- Pass: the cursor opens on self, or on the target, as in `artifacts/implement-084c-w770/dwfc/nt2_ref.png` and `j3_ref.png`.
  Enter attacks the pick; Escape sends nothing.
- Optional `paired`: partner at 20, 22, 24, 26, 27.5, 29 and 50.5 yalms; record the arrow colour in each client.

### 2.6 Call for Help in the Commands list

`kuluu-next-1yjl.132`, row `Right on Disengage in the engaged Commands list shows Call for Help`. `paired`.

- Engage a mob, open the engaged Commands list, Right on Disengage. Capture. Left, capture. Right, Right, capture. Then Enter.
- Pass: the row reads `Call for Help` with help `Call for help.`, as `artifacts/implement-084c-w762/unblock_menu/pair_ref.png`.
  Left, the second Right and the list after Enter match the reference (not observed before).
- `/blockhelp on`: Right leaves `Disengage`. Then `/blockhelp off`.

### 2.7 Gun aim hold loop

`kuluu-next-y2h02`, row `Ranged attack with a gun: loop period of the aim hold clip gu10`. `Kuluu only`.

```
!changejob RNG 75
!additem 17248
!additem 17340 12
/equip range "Arquebus"
/equip ammo "Bullet"
/ra <t>
```

- Trace the own id. Pass: one `gu1?` loop lasts 1.29 to 1.58 s (reference 1.43 to 1.47 s).
  A bow aim loop `yu1?` reads near 1.42 s, and was 2.0 s.
- Reference half: `artifacts/implement-084c-w775/gun_ref.json`, `gun2_ref.json`.
- Optional, `paired` (`kuluu-next-f6s0.22.13`): side view of the muzzle flash, the gun case, an idle chakram at the hip.

### 2.8 Relayed players beyond 12 yalms, on foot and mounted

`kuluu-next-f6s0.67.86.10`, row `Remote player whose position report lies more than 12 yalms away is placed there with the idle clip`. On foot `Kuluu only`; mounted `paired`.

- Partner at x -400, z -50 in zone 100 (`send ... --json '{"cmd":"move","x":-400.0,"y":368.0,"z":-50.0,"heading":0}'`).
  Trace id 51 on Kuluu. Jump along x by 11, 11.8, 12.2, 13.5 and 20 yalms, 6 s apart, alternating the sign.
- Pass: 11 and 11.8 move over about 4 frames with `run0`. 12.2 and more are placed at once with `idl0`.
- Mounted: the partner sends `!chocobo`, runs with moves at 30 Hz, and leaves one 1.5 s gap. Trace both observers.
  Pass: Kuluu places or ramps as the reference does.
- Reference half: `docs/relayed-runner-clips-and-warp-paired-implement-084c-w776-20261226.json`, `artifacts/implement-084c-w776/w1`.
  `artifacts/implement-084c-w776/warp.py` is the template for the jumps.

### 2.9 Mount size, rider seat and nameplate

`kuluu-next-wg4z6`, `kuluu-next-q1fov`, `kuluu-next-mthoy`. `Kuluu only`. Trialdk and Trialdr are Galka M.
Rows: `Chocobo mount size under a Galka rider (own and remote)`, `Chocobo rider nameplate height, remote and own, at a matched camera`, `Own nameplate height on a Raptor, Galka rider`, `Raptor rider seat height, Galka rider (own)`, `Chocobo rider seat height on the chocobo (local and remote)`.

```
!exec player:setPos(-559,0,680,192,102)
!mount 0
/dismount
!mount 2
```

- `PD preflight --match-focal` needs the reference; with Kuluu only, set the focal to 350.
- Chocobo, own: mount width and height 0.9 to 1.1; rider head top y 130 and name row about 36, each within 4 px.
  Compare `artifacts/implement-084c-w786/seat/own-ref-final_ref.png`.
- Raptor, own: rider head top y 198 and name row 119, each within 4 px (`raptr_ref.png`, same folder).
- Remote view: swap which character mounts; name rows within 2 px.
- Hume M: offline, set `char_look.race=1` for 46 and 47 on this slot and mount the chocobo again.
  Pass: name rows 62 to 71 and head top 131 to 132 (`artifacts/implement-084c-w761/i4/lref_ref.png`).
- Matched rows at risk: mounted start and stop poses, the chocobo and raptor models, another player's Raptor.

### 2.10 Mounted name rise by rider pose

`kuluu-next-f6s0.115`. No scorecard row. `paired`.

- At the same pose: `!mount 29`, `!mount 37`, `!mount 1`, then `!mount 3`.
  For `!mount 3` the rider must be Elvaan F: offline, `local <N> sql "UPDATE char_look SET race=4 WHERE charid IN (46,47)"`.
- Pass: the name height agrees within 0.1 yalm. Also read the turn of `!mount 3` with the female rider.
- Static values: `docs/mounted-name-rise-static-read-implement-084c-w798-20261227.json`.

## Sheet 3: events, event windows, macros

Shared server, Trialak (41, Kuluu) and Trialar (40, reference), leased. Record both positions first and restore them.

### Smoke

`!zone 230`, `!cs 862`, answer or Escape, `!zone 261`. Pass: the event opens and closes, and control returns.

### 3.1 Ceizak event 36: clip lengths

`kuluu-next-iu3jg`, row `Playback rate of event, death and swing clips whose stage duration differs from the clip length`. `kuluu-next-f6s0.67.86.9`, row `Event actor clip sequences: Ceizak event 36, actors 17846780 to 17846787`. `Kuluu only`.
About 9 minutes.

```sh
python3 scripts/motion_trace.py kuluu --socket /tmp/<A>.sock start --ids 17846780,17846781,17846782,17846783,17846786,17846787 --capacity 65536
PD --side kuluu replay-keys docs/trial-goldens/event-36-ceizak-keys.json --anchor mark > build/<A>/replay.log 2>&1 &
```

- Read the trace twice, near 280 s and 540 s, with `motion_trace.py ... read`. A read drains the ring.
- Pass on 17846782: one `ae20` loop lasts 1.44 to 1.76 s (1.6 s; natural 2.0), and one `ae30` loop 1.26 to 1.54 s
  (1.4 s; natural 2.53). `ae20` starts near 271 s and `ae30` near 285 s after `!cs 36`.
- Pass on 17846783: `dft0` on slot 0 from 290 to 320 s, with no `wlk0` turn step (stage 38 passed; regression).
- Reference half: `docs/event36-actor-clip-sequences-paired-implement-084c-w182-20261224.json`,
  `artifacts/implement-084c-w182/event30/` and `dense30/`, `artifacts/implement-084c-w787/ev36-ref.json`.
- Keep the clip-sequence row `different` unless every actor's sequence agrees.

### 3.2 Three matched event rows after the stage-rate rule

`kuluu-next-iu3jg`. `Kuluu only`. The rule now reaches every routine.

- Row `Event actor link set and cleared (event opcode 0xAE subs 5 and 6): Celennia Memorial Library event 7`:
  `!zone 284`, `!cs 7`. In the link window actor 32 plays `aa70` in frame step with actor 15's `ad00`.
  `PD --side kuluu golden event-ae-link-zone284-cs7-idx32-w17 --check` inside the window.
- Row `Event player walk clip end and event emotes: Ceizak event 36`: score from the 3.1 trace
  (`docs/event36-batch16-check-implement-084c-w282-20261225.json`).
- Row `Ceizak event 36 end scene: book, cave map and tiger (440 to 500 s)`: score from the 3.1 trace and one frame
  (`docs/event36-motion-stage-check-implement-084c-w390-20261225.json`).
- The Bead names the clips `aa70`, `ab30` and `no00`, not the rows. These three rows are this runsheet's choice.

### 3.3 Macro under an event dialogue, `<st>` pick, editor cursor

`kuluu-next-zdd.20`, `.20.6`, `.20.7`. Rows `Macro running when an event dialogue opens: its later lines still run at their waits`, `Macro execution: a sub-target line holds the later lines, which run after the pick is confirmed and not after a cancel`, `Edit Macros grid: the cursor follows the button stepped to with Prev and Next in the edit window`. `Kuluu only`.

```sh
mkdir -p build/<A>/kuser/29 && cp <M>/artifacts/implement-084c-w768/macro-fixture/kuser-29/mcr* build/<A>/kuser/29/
```

- Add `--user-dir "$PWD/build/<A>/kuser"` to the launch. Ctrl1 is SixLine, Ctrl2 is Wait, Ctrl3 is `/echo Q1`.
- Zone 230: hold Ctrl, tap 2, release, then `!cs 862`. Move the dialogue cursor. Pass: `A1`, `A2` and `A3` print at their waits
  (`artifacts/implement-084c-w761/i3/ev_ref.png`). Stage 38 dropped `A3`.
- Zone 102: Ctrl+2 then `!cs 205`. Lines still print during the opening camera (matched row, at risk).
- Edit Ctrl5 to `/echo s1`, `/target <st>`, `/echo s2`. Run it: `s2` prints only after Enter. Run again and Escape: no `s2`.
- Edit Macros, open Ctrl1, Enter on Next twice, Escape. Pass: the grid cursor is on Ctrl3 (`i1/next-enter_ref.png`, same folder).
  `PD --side kuluu golden menu-nov-l2-macros-edit-w439 --check` checks the menu state at the grid.

### 3.4 Older chat lines under a waiting message

`kuluu-next-f6s0.27.99`, row `Event dialogue message window: earlier event lines after a query answer or a new event (synthetic provider)`. `Kuluu only`. Zone 230.

```
!pos -10.3 2.1 -3 230
!exec for i=1,4 do player:printToPlayer("older row "..i) end
```

- Talk to Ailevia (event 615). Do not press Enter. Capture at 9, 19, 29 and 40 s.
- Pass: about 8, 6, 4 and 2 drawn lines; no capture differs by more than 2 s of timing. The waiting message stays.
  At the selection menu the count holds.
- Reference half: `docs/event-message-log-idle-hide-observations-implement-084c-w789-20261227.json`,
  `artifacts/implement-084c-w789/ailevia-615-prompt-40s-query-30s.jpg`.

### 3.5 The same rule in long NPC menus (timed reading)

`kuluu-next-f6s0.27.102`, row `Chat log rows in a long NPC menu event: older lines leave under a waited message (event 347, Namonutice, Ramua recipe lines)`. `paired`. Zone 230.

- Talk to Namonutice. Hold line 1 for 30 s, confirm, capture within 2 s, then at 7 s and 12 s, in both clients.
- Pass: both clients show both lines at 2 s and line 2 alone at 7 s. Line 2 alone at 2 s means the rule is incomplete.
- Then the fashion query of event 347 against `artifacts/survey-b64a-w15/z236-appear_ref.png` and the other `z236-*` frames.

### 3.6 Query window as wide as its title

`kuluu-next-y8lyn`, row `Event query window: a prompt wider than every row is drawn whole (Ramua recipe advice)`. `Kuluu only`.

- `!pos -183.75 11 252 231`, talk to Ramua (17723430), Information on synthesis materials, Recruit.
- Pass: the whole question, with its `?`, draws inside the window, as `artifacts/survey-b64a-w11/craft/rec_ref.png`.
  A short query keeps width 366.

## Sheet 4: towns: windows, targeting, map, camera

Shared server, Surveysixn (21, Kuluu) and Surveysixr (20, reference), leased. Record job and position, and restore them.
Never answer Yes to a bid, a purchase or a sale. Measure with `python3 scripts/ink_metrics.py`.

### Smoke

`!zone 234`, open `-`, walk the root rows with `PD --side kuluu menu-seek`, Escape, `!zone 230`. Pass: every window opens and closes.

### 4.1 Dismount question

`kuluu-next-zqlo.31.172`, row `Dismount question: Yes and No answer rows`. `Kuluu only`. Zone 106, `!chocobo`.

- `PD --side kuluu key subtract`, `menu-goto Dismount`, `key Enter`, capture.
- Pass: pills side by side in a 252x88 box, x133..381 y563..645 within 4 px, no help bar, as
  `artifacts/implement-084c-w785/ui/dismount_ref.png`. Choose No, then `/dismount`.

### 4.2 Commands submenus and side pill menus

`kuluu-next-wt9zl`, row `Commands > Magic category submenu rows: choice bar capsules`. `kuluu-next-zqlo.31.170`, row `Side pill menus (Communication, Bazaar, Linkshell item): width, title and help`. `Kuluu only`.

- F1, Magic, Right; Commands, Chat, Right; Commands, Abilities. Pass: every row has a capsule, and `Linkshell 2` fits its bar.
  References: `artifacts/survey-b64a-w11/magic/submenu_ref.png`, `artifacts/implement-ec11-w32/b1_selector_ref.png`,
  `artifacts/implement-3417-w12/ref/pabil_ref.png`.
- Communication (both rows), Bazaar root, Linkshell item. Pass: 111 px wide within 4 px (x1152..1263); the help title and line
  follow the row. `artifacts/implement-084c-w785/ui/ref-communication_ref.png`, `ref-bazaar_ref.png`, `ref-lsitem_ref.png`.

### 4.3 Bazaar Set Prices and the NPC shop

`kuluu-next-zqlo.31.171`, row `Own bazaar Set Prices item card and price box`. `kuluu-next-zqlo.31.175`, row `NPC shop Buy list and item card placement`. `Kuluu only`.

- `!additem 16385`, Bazaar, set a price, then cancel. Pass: card x130..496 y241..311 and price box y241..295, within 4 px
  (`ui/ref-bazaar-price_ref.png`). Rare/Ex badges are not drawn; note that.
- `!gotoname Boytz`, Buy. Pass: list y48..236, card x130..496 y241..311, within 4 px
  (`ui/ref-boytz_ref.png`, `ref-shopbuy_ref.png`). Glance at Sell and the quantity box.

### 4.4 Auction: scroll bar, history line, card

`kuluu-next-zqlo.31.177`, row `Auction Bid item list: scroll bar`. `kuluu-next-zqlo.31.174`, row `Auction price history empty line: text size and face`. `Kuluu only`.

- Bid, Weapons, Hand-to-Hand. Pass: a bar at the right inside edge, panel x16..382 y48..236, rows 16.2 to 19.8 px
  (`artifacts/implement-084c-w575/h13_ref.png`).
- Price History on an item with no sales: cap 10 to 12 px, line width 0.9 to 1.1 of `h4_ref.png`. One with sales: no overflow.
- Matched rows at risk (`.164`, `.165`): the detail card stays 78 to 96 px high and the same on Sell.

### 4.5 Cursor band and Area list

`kuluu-next-zqlo.31.166`, row `Menu list cursor bar spans the whole row in Search area and Linkshell lists`. `kuluu-next-zqlo.31.173`, row `Search area list: right column text and row indent`. `Kuluu only`.

- Search, area list: band x32..374, labels indented 14, tags left-aligned near x262, counts near x318.
  `artifacts/implement-084c-w749/rsearcharea_ref.png`. Linkshell list: band x20..374 (`implement-084c-w109/linkshell-ref-list.png`).
- Kuluu label spans were about 1.2 times smaller. Measure them and record the ratio.

### 4.6 Row icons

`kuluu-next-zqlo.31.176`, `.178`, `.179`. `Kuluu only`.
Rows: `Key Items and Emote List: icon at the row start`, `Currencies list: bead mark at the row start`, `Help Desk menu: bead mark at the row start`, `Records of Eminence Objective List: bead mark on category rows`, `Quest log root: bead mark at the row start`, `Config pages: bead mark before each section heading`.

| Window | Pass (within 2 px) | Reference |
| --- | --- | --- |
| Key Items categories | bead x16, label x31 | `implement-084c-w749/rkeycat_ref.png` |
| Emote List | face x11, label x30 | `implement-084c-w749/remote_ref.png` |
| Currencies pages 1 and 2 | bead x59..67, label 74 | `implement-084c-w113/currencies_ref.png` |
| Help Desk root and one sub-page | bead x28..35, label 45 | `implement-084c-w749/rhelp_ref.png` |
| Quests root | bead at Current, Completed, RoE | `implement-084c-w302/item4_eminence/quests_root.png` |
| RoE Objective List | bead on category rows; state orbs stay | `.../item4_eminence/objective_page_next.png` |
| Config Gameplay, Global, Gamepad | bead before each heading; labels unmoved | `implement-084c-w87/configpage_ref.png` |

Also open a quest region list and a mission list. A list over 8 rows has a bar and its rows do not move (no row, no frame).

### 4.7 Map grid cell

`kuluu-next-l05qz`, `kuluu-next-zdd.141`, row `Grid cell letters and numbers on both sides of a cell edge (Selbina 17.752, 59.993)`. `Kuluu only`. Zone 248.

- `!pos 17.752 -14.5586 59.993 248` reads `(H-8)`. z 60.6 reads H-8 and 60.65 reads H-7.
- Reference half: `artifacts/implement-084c-w770/zdd141/` and `docs/shadow-map-cell-light-fade-rules-static-read-implement-084c-w715-20261226.json`.

### 4.8 NPC hide-name bit

`kuluu-next-xwgdy`, row `NPC name hidden by name_vis bit 0x08 (GM hideName)`. `Kuluu only`. Take `lease.py acquire zone:230 --ttl 30m` first.

```
!pos -2 -2 50 230
/targetnpc
!exec target:hideName(true)
!exec target:hideName(false)
```

- Pass: Ephauge's name hides while set and returns; the cursor tip stays about 14 px above the head
  (`artifacts/implement-084c-w778/hid_ref.jpg`, tip at 639,199). Always send `false` before you release the lease.

### 4.9 Holiday tree pose

`kuluu-next-6456g`, row `Northern San d'Oria holiday trees: every tree in view is drawn, near and beyond 35 yalms`. `Kuluu only`. Zone 231.

- `!exec player:setPos(-24,0,66,48,231)`, wait 30 s, then `printf '{"query":"model_draws"}\n' | nc 127.0.0.1 <K>`.
- Pass: 17725440, 17725441 and 17725449 are submitted, and the frame shows the trees of
  `artifacts/implement-084c-w776/tree/fresh_r.png`, at the same places within 4 px.

### 4.10 Camera and Status regression

`kuluu-next-7m8.17`, `kuluu-next-zdd.9`. `Kuluu only`. No row.

| Inputs | Golden |
| --- | --- |
| `!pos -136.9 0 -65.58 234` | `camera-yaw-pos-bastok-mines-wall-w43` |
| from zone 7, `!pos 11 1.7 -30.5 230` | `camera-yaw-pos-open-230-w348` |
| Mog House, `Back to Town`, `Area you entered from` | `camera-seat-mog-door-exit-8mtd7` |

- Also toggle first person, orbit against a wall, and open and close an event. No snap or stuck camera.
- Status: open each page once; the HP and MP HUD stays.

## Sheet 5: world render, weather, Mog Garden

`local any lock acquire --why inject --full --from trial`. Surveyfivn (18) and Surveyfivr (17); Shade pair for 5.6.
Surf moves, so sample a whole 31 s wave. Never score one frame. Wait 60 s after `!setweather`.

### Smoke

Zone in to 103, 100, 151 and 280 in turn. Pass: no crash, no `wgsl` or shader error, no missing zone.

### 5.1 Surf order in Valkurm, Buburimu and Yahse

`kuluu-next-fk50.198`, rows `Valkurm Dunes night far water brightness (zone 103, Vana 23.5 to 23.8, weather 1)`, `Valkurm Dunes near water brightness at noon with surf phases matched (zone 103, Vana about 12.3, weather 1)`, `Buburimu Peninsula surf and crest brightness from the shore (zone 118, -150 19.1 -340, weather 1)`. Yahse and Valkurm `Kuluu only`; Buburimu `paired`.
The stage 38 walk ran before main's birth-order rule (`5c889a81d`, `fc2c0a82d`) replaced ours.

- Valkurm: `setPos(-752,-11.646,216,138,103)`, look rotation 94.78, pitch -0.31, Vana 18.8 to 20.2, weather 1, 24 frames over 41 s.
  Pass: mid water green minus red median 26 or more (reference 32), level swing 17 or less (reference 9.5).
  Night 23.5 to 23.8, pitch -0.45: far, near and mid boxes 0.90 to 1.10.
- Yahse: `setPos(361,4,-211,0,260)`, weather 0, Vana 9.5 to 13. Pass: no crest over the haze; near sea 0.90 to 1.10;
  crest term near -3.4 and level ratios 0.97 to 1.06.
- Buburimu: zone 118, `-150 19.1 -340`, rotation 64, pitch -0.349, weather 1. Pass: box medians 0.90 to 1.10, swing within 1.6 times.
- Reference half: `docs/stage38-render-walk-implement-084c-w735-20261227.json`, `artifacts/implement-084c-w735/walk/s37/surf/` (`eR*`, `fR*`),
  `artifacts/implement-084c-w532/day_shot.png`, `artifacts/implement-084c-w735/yahse/`.
- Capture scripts: `artifacts/implement-084c-w735/walk/s37/surfpair.py`, `sb.py`, `night.py`. They read
  `build/implement-084c-w735/poses.py`; copy both to `build/<A>/` if it is still there.

### 5.2 Rain sheets

`kuluu-next-fk50.209`. Matched rows at risk. `Kuluu only`.

- `!zone 104`, `!exec player:setPos(-97,4,385,0,104)`, `!setweather 6`: curtain and splash stay world-fixed at 4 yaws and 3 pitches.
- `!zone 102`, `!setweather 6`: rain and the pond from (-30,17.7,105) as in stage 38 (whole frame 1.02, pond 1.04).
- Reference half: the walk record above and `docs/world-zones-pond-rain-paired-observations-survey-solo-w3-20261204.json`.

### 5.3 Leviathan arrival brightness

`kuluu-next-fk50.211`, row `Leviathan arrival swirl bands (mesh hyun): brightness and opacity of the near bands`. `Kuluu only`.

```
!exec player:setPos(-80,0,-480.1,0,100)
!changejob SMN 75
!addspell 300
/ma "Leviathan" <me>
```

- Frames 0.2 s apart through the arrival.
- Pass: the upper-left band box reads 214 to 255 per channel (reference 238,239,238; Kuluu was 88,99,86).
  Bands still fall from upper left to lower right, and no grey slab appears (matched rows at risk).
- Reference half: `artifacts/implement-084c-w735/s38/lev_ref.png`.

### 5.4 Castle Oztroja Torch Stand

`kuluu-next-fk50.212`, row `Castle Oztroja Torch Stand fire (routine eva1): flame and glow shape`. `kuluu-next-fk50.151`, row `Particle sheet orientation: setup word 0x4001 batched (Castle Oztroja Torch Stand glow hi) and 0x4000 alone (Western Altepa in10) at two camera pitches`. `paired`.

```
!exec player:setPos(-97.134,24.25,-105.979,0,151)
!exec GetNPCByID(17396183):entityAnimationPacket('eva1')
```

- Capture at level and at pitch about 0.31. Pass: a soft flame and glow as the reference, with no flat squares.
- Batched 0x4001: also take one reference draw log of `hi` at both pitches. Kuluu reads X (0.129,0,0) and Y (0,-0.109,0)
  on the screen plane, within 0.01.
- Stored still: `artifacts/implement-084c-w735/s38/oztroja_ref_1.79.png`.

### 5.5 Environment consumers against stage 38

`kuluu-next-7m8.22`. No row. `Kuluu only` (`<OLD>` against `<BIN>`).

- Same pose, Vana hour and weather in zone 230, zone 102 and one cave; then one change to weather 6 and one thunder weather.
- Pass: fog, ambient, sun, sky and weather sound agree by eye and within 3 levels on frame means. Lightning still flashes.

### 5.6 Mog Garden with and without the actor limit

`kuluu-next-f6s0.18.11.8.12`, row `Mog Garden event 2044 end: which NPC models remain drawn (Green Thumb Moogle, furrows)`. `kuluu-next-6456g`, row `Actor bodies in a crowded zone: the nearest 50 actors have one, doors and lifts first`. `Kuluu only`.
Shadenative in zone 280. Launch once with `KULUU_ACTOR_LIMIT=50` and once without it.

```
!pos 3 0.1 2.053 280
!exec for id=17924128,17924140 do GetNPCByID(id):setStatus(0) end
!exec player:setLocalVar('synS',1)
!exec player:startEvent(2044)
!release
```

- Talk to furrow 17924128 first and Enter through event 1012. Then start event 2044 and send `!release` after 60 s.
- With the limit: the drawn set before 1012, after each event end, and after `!zone 230` and back reads 50, 54, 54, 50,
  and after each event the Green Thumb Moogle and furrow NPCs have no model.
- Without it: every NPC that the server does not hide draws. That is the intentional baseline.
- `PD --side kuluu golden event-keep-mog-garden-susuroon --check` after the event.
- Reference half: `docs/mog-garden-event-end-actor-budget-implement-084c-w370-20261225.json`, `artifacts/implement-084c-w370/garden/`.
  The record used a `trove-chests` snapshot. Its furrow loop stops with a Lua error at the first absent id; that is expected.

### 5.7 Title scene in zone 130

`kuluu-next-zf1e`. No row. `Kuluu only`. No login.

```sh
env -u KULUU_CREDENTIALS_FILE -u KULUU_CHARACTER KULUU_TITLE_SCENE=130 KULUU_UNFOCUSED_CONTINUOUS=1 BEADS_ACTOR=<A> \
  python3 scripts/run-client.py --executable <BIN> --timing --graphics-profile saved --fps-cap 60
python3 scripts/capture_keydrive.py --port <K> --burst --fps 30 --seconds 30 --out build/<A>/title130
```

- Repeat until both zone 130 scenes are captured; the log names each. Pass: no face changes A-B-A on still geometry.
- A clean result on a loaded host is weak. Prefer the quiet hold of the frame-time case.

## Cases that need a quiet host

Take `host_capacity.py quiet --actor <A> --ttl 20m`, and end it with `quiet --end`.

### Q.1 Frame time in Lower Jeuno

`kuluu-next-6456g`. It can block landing. `Kuluu only` (`<OLD>` against `<BIN>`).

- Surveysixn: `!exec player:setPos(-76.524,0,-113.286,0,245)`, 62 actors. Same camera in both builds.
- Launch each with `--fps-cap 120`, `KULUU_UNFOCUSED_CONTINUOUS=1` and `FFXI_PERF_TRACE=1`. Wait 60 s, then take 60 s of the
  `perf: frame` lines of the log (`dt=` and `main=`, microseconds). Run old, new, old, new.
- Pass: median `dt` and median `main` of the new build are at most 1.1 of the old. Report p95 `dt` too.
  These limits are this runsheet's proposal; the note says only "a clear slowdown".
- A failure needs a cheaper body for far actors, not the 35 yalm radius again.

Also better on a quiet host: 2.2 (engage delays), 5.7 (30 fps burst), 2.4 (bursts).

## Cases that need focus or a person

- Mouse click on a hidden alter ego (`kuluu-next-1yjl.20`): needs a cmux-cua click; it was not run for onboarding.
- Creation song and cues by ear (`kuluu-next-7m8.27.1.9`): no tool records audio.

## Cases that no fixture can produce yet

| Case | Reason |
| --- | --- |
| `/battlebgm` self only (`1yjl.20`) | No reference half. It needs the instrumented silent reference (`FFXI_SOUND_LOG=1`). |
| Map cell off the sheet (`l05qz`, row `Grid cell label for a position off the map sheet`) | No reachable off-sheet position: Selbina `!pos 900` moved the reference to 0,0. |
| Authored-path knockback (`dwfc.7.10`) | No skill with a nonzero stage velocity is identified. |
| Spell death on a magic-burst drain or instant death (`gyh8.4.1`) | No popup, so Kuluu holds nothing; no fixture forces either. |
| Flinch through a 0x09 link (`2sv12`) | No installed action file reaches it. Ranged finishes start no routine. |
| Actor limit of 130 under a mode flag (`6456g`) | The trigger of the flag is not identified. |
| Name rise on a chair (`f6s0.115`) | Kuluu does not apply it. |
| Celestite slot window, quest and mission lists (`zqlo.31.179`) | No stored reference frame. A live capture can produce the lists. |
| Key item description mark (`zqlo.31.178`) | The stored frames are on the unmounted `/Volumes/Kuluu`. |
| Creation movie, other races at equal movie times (`7m8.27.1.9`) | No reference capture at matched times; needs a creation walk in the reference. |

## Beads in the range with no case

- Checked on a stage 38 build with nothing relevant changed: `8lzur`, `fozq`, `5wrru`, `zqlo.31.168`, `f6s0.32.1.9`,
  `1yjl.20` (except above), `dwfc.9.3`, `dwfc.7.3` (its remainder is 2.9), `f6s0.27.69.3`.
- Observation or survey only, no stage 39 code to check: `f6s0.37.9`, `zdd.104`, `dwfc.7.2`, `f6s0.27.15.3`, `f6s0.27.30`.
- Event overlay survey cases with their own runsheet, not build checks: `f6s0.27.54`, `.55`, `28.17.1`, `28.19`
  (`docs/runsheets/event-overlay-batch-implement-084c-w782-20261227.md`).
- No live behaviour: `fk50.100` (comments).
- Closed already: `5gx.2`, `f6s0.22.15`, `f6s0.27.52`, `f6s0.27.53`, `iyf3`, `n2df.6`, `n2df.11`, `ou4k`, `ptu4.22`.

## Notes that disagree

- `iu3jg` says "replay Ceizak event 30". The actors and clips are those of `!cs 36`; `event30/` is a w182 folder name. 3.1 uses 36.
- `iu3jg` first gave loop lengths of 0.8 and 0.7 s; its own correction says 1.6 and 1.4 s.
- `y8lyn` says Ramua is in zone 230. Id 17723430 and the w16 runsheet put Ramua in zone 231. 3.6 uses 231.
- `zqlo.31.172`: `docs/quick-commands-observations.json` keeps an empty help bar frame; the w785 frame has none. 4.1 follows w785.
- `fk50.198` rows are `matched` from a build that used a draw-order rule no longer in the tree. 5.1 re-checks them.
- `dwfc.7.3` accepted a Hume-only plate match; with a Galka it differs, owned by `wg4z6`.
- `fk50.151` calls in10 matched and the batched 0x4001 sheet unverified; one scorecard row still holds both as `unverified`.
