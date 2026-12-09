# Census gap runsheets: event NPC and pet visibility, negative-delay routines, 0x038/0x03A model families

Author: survey-131d-n538, 2026-12-09. File-only preparation. No client, server or lease was used.
Owners: `kuluu-next-jwz8` (section 2), `kuluu-next-5j7f` (section 3), `kuluu-next-ypv7` (section 4).
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`. Kuluu: baseline menu profile.
Gaps: `docs/feature-census-gaps/npc.json` (jwz8) and `docs/feature-census-gaps/world-render.json` (5j7f, ypv7).
Status labels: "read" means seen in a cited file. "unchecked" means not run. Check every unchecked item in the hold.
Never write a row as matched from one run. Give every different row a reason class and a Bead.

## 1. Common method

| Item | Value |
| --- | --- |
| Gate | `python3 scripts/host_capacity.py reserve --actor <actor> --pair`, then `python3 scripts/hub_push.py --sync` |
| Server | Ephemeral local lock slot. Lease: `python3 scripts/synthetic_provider.py local any lock acquire --note <owner bead>`. Stop on `held by`. Label rows "synthetic provider, not LSB-produced behaviour" where a packet is injected. xi-trial is not needed |
| Clients | `scripts/run-reference.py --reference-root reference/xi-on-anything --accept-agreement` and `scripts/run-client.py --menu-profile baseline`. One leased character per side |
| Driver | `python3 scripts/pair_drive.py --ref-port P --agent SOCK --key-drive K script FILE`; scratch under `build/<actor>/` |
| Release | Stop clients by own PID (`scripts/reference_stop.py`, `/shutdown`). Release lease and host reservation. Restore moved characters |

Each section is one hold. Sections 2 and 3 can share one lease. Section 4 reuses the w397 harness.
Staging for jwz8 reuses the w122 and w123 fixture (read: `docs/event-head-look-0x79-2-survey-8d0c-w122-20261209.json`, `docs/event-other-pc-visibility-survey-8d0c-w123-20261209.json`).

## 2. kuluu-next-jwz8: event visibility of NPCs and pets

### 2.1 What is known

- PCs: the reference hides other PCs while its own player is in zone 53 event 300 (paired, needs-fix `kuluu-next-f6s0.67.50`). The viewing client's own event state decides. This section does not rescore it.
- Static reading (w123 `reference_rule`, read, evidence only): each frame the reference hides an actor unless it takes part in the event. It ORs event mode word A (opcode 0x38 operand with 0x2000 set) and word B (server 0x032/0x033/0x034 or 0x00A). A PC is hidden when the result has bit 0x02. Any other actor (NPC, mob, pet, trust) is hidden when it has bit 0x10.
- Event 300 runs 0x38 with value 0x0013, so word A is 0x2013: both bits set. Prediction: the reference hides non-participant NPCs and pets in event 300. This is a prediction, not an observation. The trial must observe it.
- Not observed so far: no NPC stood in the event camera and no pet was in the fixture (w123 `hidden_set`).

### 2.2 Fixture

| Item | Value |
| --- | --- |
| Zone | 53 Nashmau (Kuluu and reference characters both) |
| Event | Halshaob (server id 16994427, index 123) event 300. Server: `!exec InteractionGlobal.lookup:addDefaultHandlers(53,{Halshaob={event=300}})`. Revert with `!reloaddefaultactions` |
| Positions (w123) | Listener L: `!exec player:setPos(25.9,-6,-83.9,27)`. Spot O (event camera background, left of listener): `setPos(23.4,-6,-82.0)`. Spot M (beside Halshaob, in the normal camera): `setPos(28.5,-6,-83.9)`. Use `setPos(x,y,z,rot,53)` after any cross-zone move. Chat form `!pos x y z 53` also works |
| Event player | The reference character stands at L and talks. The Kuluu character is the observer-side pet owner at O. Repeat with roles swapped for Kuluu in the event |
| Event end | Event 300 ends with the decline answer when Enter takes the default. Repeatable |
| NPC in camera | A real NPC or synthetic mob standing at spot O or near it. Option 1: `python3 scripts/synthetic_provider.py local 0 synmob --zone 53 --race 1 --pos 23.4,-6,-82.0` (prints the `!pos` line and restarts the map server). Option 2: a stock Nashmau NPC moved into the camera with `!exec GetNPCByID(<id>):setPos(23.4,-6,-82.0)` (unchecked: read the id with `!exec player:printToPlayer(tostring(GetMobByID(...)))` first). Record its server id, index and model |
| Pet in camera | Give the character at spot O a job with a pet: `!changejob SMN 75`, `!addallspells`, summon Carbuncle (spell 296 by the usual cast), or `!changejob BST`/`PUP` and call the pet (unchecked: no pet is staged in any prior survey). Fallback: Option 2 plus `!exec player:spawnPet(...)` (unchecked; LSB name check needed). Record the pet's id and index |
| Pet of the event player | Second pass: summon the pet on the character that enters the event. A pet owned by the event player is a different row from a pet owned by another player |

Staging must put the NPC and the pet at spots the event camera frames. The first w123 spot (both PCs on one point) hides the second PC behind the nameplate; use O as before.

### 2.3 Ordered inputs, both clients

The reference character is in the event first (pass A), then Kuluu (pass B). The other client stays idle at spot O with the NPC and pet beside it.

1. Both log in at spot L and O (above). Place the NPC and pet at O. Run the compare step `pre` below.
2. Talk to Halshaob. Kuluu agent: `action talk target_id 16994427 target_index 123`. Reference: `python3 scripts/reference_target.py --index 123`, then Enter.
3. Press Enter with 1.8 s gaps. w123 needed 27 presses to reach "I'll be here when you make up yer mind." then one more press ends the event. Capture at E3 (about 3 s), E12 (about 25 s) and then 0.5 s steps after the last Enter.
4. After the event, wait 8 s and capture again.
5. `!reloaddefaultactions`. Swap roles and repeat (pass B).

### 2.4 pair_drive script

Write `build/<actor>/run.jsonl`. Set `OUT=build/<actor>/shots`. Reference-only steps use `"side":"ref"`. Kuluu-only steps use `"side":"kuluu"`.
The visibility itself has no state path (w123 `probe`: reference `event_actors[].drawn` covers event-AE slots only, Kuluu lists the entity but not its draw state). Frames are the observation. `compare` records entity presence and names; it does not decide visibility.

```jsonl
# fixture: both characters in zone 53, NPC and pet placed at spot O, Halshaob event 300 handler active
{"do":"chat","line":"!exec InteractionGlobal.lookup:addDefaultHandlers(53,{Halshaob={event=300}})","side":"ref"}
{"do":"chat","line":"!exec player:setPos(25.9,-6,-83.9,27)","side":"ref"}
{"do":"chat","line":"!exec player:setPos(23.4,-6,-82.0,27)","side":"kuluu"}
{"do":"sleep","s":3}
{"do":"compare","paths":["entities[name=Halshaob].name","entities[name=Halshaob].pos.x"],"loose":true}
{"do":"capture","name":"A_pre","out":"build/ACTOR/shots","expect_change":false}
{"do":"golden","name":"npc-event-vis-z53-pre-entities","paths":["entities[name=Halshaob].name"],"side":"ref"}
# pass A: reference in the event (talk start by reference_target.py --index 123, then Enter)
{"do":"key","side":"ref","keys":["enter"]}
{"do":"sleep","s":3}
{"do":"capture","name":"A_ev3","out":"build/ACTOR/shots","expect_change":true}
{"do":"key","side":"ref","keys":["enter"],"gap":1.8}
{"do":"sleep","s":22}
{"do":"capture","name":"A_ev25","out":"build/ACTOR/shots"}
# ... repeat Enter with 1.8 s gaps until the closing line, then the final Enter
{"do":"capture","name":"A_end0.5","out":"build/ACTOR/shots"}
{"do":"sleep","s":1}
{"do":"capture","name":"A_end1.5","out":"build/ACTOR/shots"}
{"do":"sleep","s":1}
{"do":"capture","name":"A_end2.5","out":"build/ACTOR/shots"}
{"do":"sleep","s":6}
{"do":"capture","name":"A_end8","out":"build/ACTOR/shots"}
{"do":"compare","paths":["entities"],"loose":true}
```

Replace `ACTOR` with the worker actor. Write the talk start as a `chat`-free step: the talk command is outside `pair_drive` for the reference (`reference_target.py`) and uses the agent `action talk` on Kuluu; run those by hand between steps and log them with `{"do":"note","text":"..."}`.
Golden: a `golden` record needs a state path. Entity presence (`entities[name=<NPC>].name`) is the only path available; record it before and after the event with the reference attached. Do not record a golden for the hidden state itself. There is no path for it.
Pass B repeats the same script with `"side":"kuluu"` on the talk and `"side":"ref"` on the idle observer.

### 2.5 Expected observations

| Row | Reference expected | Kuluu expected (w123) |
| --- | --- | --- |
| Other-owned pet during event | Absent from the event camera and its nameplate absent while the viewer is in the event (prediction from bit 0x10) | Drawn (Kuluu hides nothing, w123) |
| NPC non-participant during event | Absent (prediction) | Drawn |
| NPC and pet after the event | Redrawn about 1 s after the camera returns, nearest first (frame bound) | Drawn throughout |
| Viewer not in event | Both clients draw the NPC and pet | Same |
| Halshaob, event participants | Drawn (participant) | Drawn |

Score each of the three live rows separately: NPC, pet of another player, pet of the event player. If the reference draws one of them, record the prediction as refuted and score matched where Kuluu also draws it.

### 2.6 Stop conditions

- The NPC or pet cannot be placed inside the event camera: record the failed step and stop. Do not guess a position.
- No pet can be staged within 10 minutes: score NPC rows only. State pets unstaged and keep the owner Bead open.
- The reference character is K.O. or the event does not start (the `addDefaultHandlers` call is lost on zone change): stop, run `!reloaddefaultactions`, report.
- A frame is not fresh (`capture` exit 5): repeat once, then stop.
- Cleanup: `!reloaddefaultactions`, restore the character rows, release the lease.

## 3. kuluu-next-5j7f: walked negative-delay routines (e1cl, pkid, llll, s004)

### 3.1 What is known (read)

- Reference reads delay and duration as signed 16-bit and clamps a negative balance to 0. Kuluu reads unsigned (`ffxi-dat/src/scheduler.rs`, `read_u16` for delay and duration; the signed fix is not landed as of this commit).
- Door `_1b0` `into` is paired (`docs/door-1b0-into-arrival-survey-67d9-p101-20261206.json`): reference 0.107 s, Kuluu snaps. Not re-run here.
- The four routines (static, `docs/feature-census-gaps/world-render.json`, w35 route):

| Routine | Zone | File and path | Negative stage |
| --- | --- | --- | --- |
| `pkid` | 9 Pso'Xja | file 109, ROM3/0/8.DAT, `d_ga/door/_i9x/pne4` | duration -224, 0x3F delay -234 |
| `llll` | 54 Arrapago Reef | file 154, ROM4/0/7.DAT, door `1pba` | 0x3F duration -820, 0x03 delay -1020 |
| `s004` | 79 Caedarva Mire | file 179, ROM4/0/32.DAT, door `2pbb` | delay -1819 |
| `e1cl` | 267 Kamihr Drifts | file 83902, ROM9/0/14.DAT, `f_ka/door/iced` | `km25` delay -440 on the last particle stage |

- e1cl correction (w124): the negative delay is on the last particle stage. Kuluu starts km25 at frame 228 like the reference. Only the routine end moves (Kuluu about 36 minutes at 30 fps). Measure routine end, not stage starts.
- Trigger is untraced for all four. The local server has no `npc_list` rows for zones 267, 133, 189, 275, 9, 54 or 79. `!entityvisual e1cl` (s2c 0x039) started nothing in the reference census (w124). Kuluu `AgentEvent::ZoneRoutineStart` had no render consumer at w124 (`kuluu-next-fk50.111`; check whether it landed before relying on 0x039).
- Kuluu plays the arrival routine from the door animation byte (`kuluu-render/src/zone_doors.rs`, routines `open`, `clos`, `into`, `intc`). The four keys here are not in that list. Auto-start applies only to a looping routine with no 0xA2 stage (`90746da43`).

### 3.2 Fixture

| Item | Value |
| --- | --- |
| Server | Ephemeral local slot. Synthetic provider door actor: render `promyvion-door-0g1-0x00e-open-8` with the DoorId bytes of the target door (read: layout in the registry fixture: UniqueNo at offset 4, ActIndex at 8, position floats at 12, 16, 20, animation byte at 31, look.size 2 at 48, DoorId at 52). Label rows synthetic provider |
| Step 0, static | Run `cargo run -p ffxi-dat --example zone-scheduler-stages -- ZONE` through `python3 scripts/cargo.py` for zones 9, 54, 79, 267. Run `zone-generators ZONE`. Record the exact door directory FourCC and routine path, and generator positions. The FourCC of the door directory is the DoorId (as `_1b0` is for `into`) |
| Position | Stand at the generator position of the routine. Routines are in zone space (`zone_space_unattached`), so the effect plays at the DAT position, not at the door actor |
| Zone 267 | Kamihr Drifts: `!pos -352 -1 285 267` is inside Icy Palisade and Territorial Lucerewe aggro range. Run `!immortal` on both characters first. A K.O. reference ignores typed GM lines (w124) |
| Zones 9, 54, 79 | Accept natural danger. `!immortal` on both |
| Door actors | Per zone, spawn one synthetic door actor per target FourCC. Use a distinct UniqueNo and ActIndex. Spawn it inside view at the generator position |
| Measure | Reference: `scripts/reference_scheduler_names.py --port P --seconds 90 --interval 0.05` (routine names with start and end times), plus `scripts/reference_particle_census.py --port P --routines` for generators. Kuluu: agent `particle_census` per frame-wait, and `RUST_LOG=info,kuluu_render=debug` for `zone_doors` lines |

### 3.3 Ordered inputs

Per routine R in `pkid` (zone 9), `llll` (54), `s004` (79), `e1cl` (267). One lease, zones in the order 9, 54, 79, 267.

1. `!zone N` on both, `!immortal` on both, `!pos` to the generator position from step 0.
2. Start the reference scheduler-name probe and the Kuluu census.
3. Spawn the synthetic door actor with animation 0 (injected on both clients with `!inject`, same as w397).
4. Trigger attempts, in this order, each followed by 20 s of probe:
   a. Animation byte values 8 then 9 (open_door, close_door) by a position update only (SendFlg 0x01, new animation byte).
   b. Animation bytes 1 to 7 and 10 to 15, one per 10 s.
   c. s2c 0x038 from the door actor to itself with key R: render `sched-0x038-routine --set 4:u32=<door id> --set 8:u32=<door id> --set 12:u32=<key as u32 LE> --set 16:u16=<index> --set 18:u16=<index>`. Compute the key: `python3 -c "import struct;print(hex(struct.unpack('<I',b'pkid')[0]))"`.
   d. s2c 0x039 with key R (`!entityvisual R`, w124 control showed no effect in the reference; try once, expect none).
5. The first attempt after which the reference probe lists R is the trigger. Repeat only that trigger on Kuluu at the same position, three runs per side.
6. Measure per side: routine start (time probe or census first live particle), routine end (probe end or census back to zero), and stage starts (generator ids appearing). For e1cl, measure live generator counts at 8 s, 20 s and 60 s after start.
7. Stop each zone run after 90 s or when the reference has listed R's end.

### 3.4 pair_drive script (per routine)

Replace `Z`, `X Y Z3`, `IDLINE` (the injected door spawn line from `render`), `ANIMLINE` (the animation update line) and `R0LINE` (the 0x038 line). Reference probes run as separate background processes.

```jsonl
{"do":"chat","line":"!immortal"}
{"do":"chat","line":"!zone Z"}
{"do":"sleep","s":8}
{"do":"chat","line":"!pos X Y Z3 Z"}
{"do":"sleep","s":3}
{"do":"chat","line":"IDLINE"}
{"do":"sleep","s":2}
{"do":"compare","paths":["entities[name=R_DOOR].name"],"loose":true}
{"do":"capture","name":"R_pre","out":"build/ACTOR/shots"}
{"do":"chat","line":"ANIMLINE"}
{"do":"sleep","s":20}
{"do":"capture","name":"R_anim","out":"build/ACTOR/shots","expect_change":true}
{"do":"chat","line":"R0LINE"}
{"do":"sleep","s":20}
{"do":"capture","name":"R_0x038","out":"build/ACTOR/shots","expect_change":true}
{"do":"compare","paths":["entities[name=R_DOOR].anim"],"loose":true}
```

Golden: no state path reads routine timing. Record the probe JSON under `build/<actor>/` and the numbers in a survey doc. Add a golden only for `entities[name=R_DOOR].anim` with the reference attached if the animation byte is the trigger.
For the Kuluu side the Kuluu agent `motion_trace` and `particle_census` run through `scripts/motion_trace.py kuluu --socket SOCK start`. Use `scripts/motion_trace.py reference --port P install` on the reference. The w397 scratch harness `build/survey-131d-w397/run.py` is ignored by Git and lives only on the host that wrote it. Rewrite it, do not copy it blind.

### 3.5 Expected observations

| Routine | Reference | Kuluu |
| --- | --- | --- |
| Any, once triggered | The negative delay clamps to 0. The routine runs to its end within seconds (for `into`, 0.107 s) | The negative delay reads 60000 plus frames. The stage with the negative value never fires, or the routine ends about 18 to 36 minutes late |
| `e1cl` | Same `km25` start. Routine end about at the clamped time | `km25` starts at frame 228. Routine end about 36 minutes at 30 fps (w124 static) |
| Trigger | Unknown; the first listed R is the discovery | Likely none: Kuluu has no trigger for these four keys. A trigger absent in Kuluu is a result: score "the routine never starts" as a different row and name the Kuluu trigger gap |

The expected-different result is the reason to run it. If the reference never lists R after all attempts in step 4, that is a null result: record the attempts and keep the Bead open. It is not a block.

### 3.6 Stop conditions

- The reference lists no R after step 4 in two zones: stop. Record the attempts. Do not guess a trigger.
- The reference character is K.O. (zone 267 especially): `!raise`, `!immortal`, retry once. Stop on a second K.O.
- Zone 54 or 79 needs a content flag that blocks entry: stop and name it.
- The synthetic door actor does not arrive in Kuluu (check `zone_doors` debug lines): stop that zone.
- Fix status: if the signed delay fix lands before the hold, re-read `ffxi-dat/src/scheduler.rs`. Expect "matched" rows then. Do not use that to skip the pair.

## 4. kuluu-next-ypv7: 0x038 and 0x03A on Tarutaru and door NPC families, DAT-only keys, untried fileNum

### 4.1 What is known (read)

Paired in w397 (`docs/s2c-sched-residuals-paired-survey-131d-w397-20261208.json`, local slot, synthetic provider):
- PC caster, 0x03A type 0 fileNum 1, 2, 3 and 4 to 10 matched; 100 and 500 differ by one census id each (reference adds g005 or ds00).
- 0x03A types 2, 3, 4, 5, 7, 8, 10, 11, 12, 13 with fileNum 1 matched.
- NPC caster Fulchia (Elvaan female town NPC, id 17719323, index 27, zone 230): reference plays slots 0 and 1 only, Kuluu plays slot 2 too (different).
- 0x038 keys tried: sswh, hits, hitl, main, init, zzzz, kan1, efon, efof, dead, plus keys in the scored sound rows (casm, cawh, chit, damg, eis3, gur1, hi10, hit5, ldam, nrm0, rifu, shwh, sway, cast, pop0, pop1, hit1, res0, res1, stnd, ei11, lc00, shge).
- Unpaired by the w397 file: Tarutaru and door NPC models, keys present only in model or zone DATs, fileNum values other than 1 to 4, 10, 100, 500.

### 4.2 Fixture

| Item | Value |
| --- | --- |
| Server | Ephemeral local slot. Synthetic provider (not LSB-produced). Chars Surveythrr and Surveythrn from w397 if they exist on the leased slot (check with `local N sql`), else any two leased characters |
| Harness | `scripts/synthetic_provider.py local N render magic-sched-0x03a-cast` and `sched-0x038-routine`. `build/survey-131d-w397/run.py` (`TAG IDS FIXTURE --set ...`) is Git-ignored, so rewrite it on the host. It does render, `motion_trace.py` on both clients, a particle census polled during the inject, and prints a verdict (clips set, census ids ref-only and kul-only) |
| Tarutaru caster and target | Tarutaru player-race look: `python3 scripts/synthetic_provider.py local N synmob --zone 238 --race 5 --pos X,Y,Z` and again with `--race 6`. Tarutaru lives in Windurst Waters (238), Windurst Woods (241) or Windurst Walls (239); a stock NPC with a Tarutaru look is the alternative (choose from `npc_list`; record look and index). Record id and index for the inject. Zone 238 chosen first, position next to the staging spot |
| Door NPC | A door actor from the registry template `promyvion-door-0g1-0x00e-open-8` (zone 16 `_0g1`, real door id 16843054, index 302, pos -279.966 0.538 280.030), position `!pos -279.97 0.54 274.0 16`. The door look (size 2 at 0x30 and DoorId at 0x34) is read. Routines on this door: `open`, `clos`. `ROM3/0/15.DAT` per the registry note |
| DAT-only keys | Step 0 static: run `zone-scheduler-stages 16` and the model-DAT scheduler listing for the Tarutaru model. List four-character routine names that appear in the DAT but not in the tried-key list above. Select all, up to 30 per hold |
| Untried fileNum | The tried set is 1 to 10, 100 and 500. Pick 11, 12, 20, 50, 99, 101, 200, 300, 499, 501, 1000 and 65535 (the u16 edge) |

### 4.3 Ordered inputs

Group the work by actor so one hold covers it.

Group A, Tarutaru models (zone 238):
1. `!zone 238` on both, place both at the staging spot, spawn Tarutaru male and female (synmob).
2. 0x03A, caster Tarutaru M, target Tarutaru F, types 0 and 1 and 4 with fileNum 1, 2, 3 (these are the w397 matched set; they give the model-family comparison). Then type 2, 3, 5, 6, 9 with fileNum 1.
3. 0x038 keys on Tarutaru M targeting Tarutaru F: sswh, hits, hitl, dead (dead leaves a corpse pose; do it last and re-zone after).
4. The same with PC characters of race Tarutaru (a leased character with `!changeface` or race row) if cheap. Skip otherwise.

Group B, door NPC (zone 16):
5. `!zone 16`, `!pos -279.97 0.54 274.0 16` on both. Inject the door spawn (animation 8, then 9 after 20 s: control, matches the `dwfc.4.9` fixture).
6. 0x038 with caster and target both the door actor: keys open, clos, then the Group C keys. The caster is a door; the reference may ignore it. Log the census.
7. 0x03A with the door as caster: types 0, 1 and 4 with fileNum 1.

Group C, DAT-only keys (zone or model DAT): for each key, one 0x038 on the best-matching actor (the one whose DAT holds it: a door key on a door actor, a skeleton key on a PC). 20 s per key, with the same trace and census.

Group D, untried fileNum: on a PC caster as in w397 (back in the Valkurm Dunes setup: zone 103, characters Surveythrr/Surveythrn), 0x03A type 0 with each fileNum value above. One census pass per value.

### 4.4 pair_drive script

For each inject, the inject line is the output of `python3 scripts/synthetic_provider.py local N render FIXTURE --name TAG --set ...`. The same line goes to both clients (reference by `chat`, Kuluu by the agent chat command; `pair_drive chat` routes it).

```jsonl
{"do":"chat","line":"!zone 238"}
{"do":"sleep","s":8}
{"do":"chat","line":"!immortal"}
{"do":"note","text":"spawn synmob Taru M/F; record ids"}
{"do":"compare","paths":["entities[name=TARU_M].model","entities[name=TARU_F].model"],"loose":true}
{"do":"capture","name":"g_pre","out":"build/ACTOR/shots"}
{"do":"chat","line":"INJECT_TAG_t0f1"}
{"do":"sleep","s":6}
{"do":"compare","paths":["entities[name=TARU_M].anim","entities[name=TARU_F].anim"],"loose":true}
{"do":"capture","name":"g_t0f1","out":"build/ACTOR/shots","expect_change":true}
{"do":"golden","name":"sched-0x03a-taru-t0f1-anim","paths":["entities[name=TARU_M].anim"]}
```

The clips, census ids and timing are read from the `motion_trace.py` reads and the census, not from `pair_drive`; the script supplies the staging, the inject timing and the frames. Record per inject: clip list with starts relative to the first clip, census ids ref-only and Kuluu-only, and repeat count.
Use a golden per scored row: the `anim` path with the reference attached, checked with Kuluu alone on a repeat.

### 4.5 Expected observations

| Branch | Reference | Kuluu |
| --- | --- | --- |
| Tarutaru 0x03A type 0, 1, 4 slots 0 and 1 | Plays slots 0 and 1 and keeps slot 2 on idle (as for Fulchia, an NPC caster) if the Tarutaru is an NPC. For a PC look the w397 PC rule: all three slots | Plays slot 2 for NPC casters (known different). For a Tarutaru race model it may differ again: the model's own clip names decide |
| Tarutaru 0x038 | No clip and no census id for hits, hitl, main, init, zzzz (as for PC); a corpse pose for dead | Same silent keys. Dead returns to idle (known different) |
| Door 0x038 and 0x03A | Unknown. A door has only door-directory routines. Expect no clip | Unknown. A routine key not in the door directory falls to nothing |
| DAT-only keys | Each key plays only when its DAT is attached to the actor. A mismatch between clients means a lookup-order difference | To record |
| Untried fileNum | The effect file differs per number (w397 100 and 500 added ids in the reference). Expect census differences for large values and none for small | To record |

All unrecorded cells are the discovery. Score "different" only after three repeats per side agree.

### 4.6 Stop conditions

- The inject has no effect on either client and the control (type 0 fileNum 1) also has none: the actor id or index is wrong. Stop and fix before continuing.
- A K.O. reference (after `dead`): re-zone before the next key. Do the dead key last.
- The Tarutaru synmob cannot be created (a map-server restart is needed and fails): use a stock Tarutaru NPC. If none can be found, report Group A as unstaged.
- The census mixes the reference and Kuluu directories: score by id presence only (w397 rule). Counts are poll-bound and are not scored.
- Over 90 minutes of hold: stop. Score what is paired and name the unpaired groups in the owner Bead.

## 5. Open facts for the worker to settle first

- Whether `kuluu-next-fk50.111` (render consumer of 0x039) landed. It decides whether the 0x039 attempt in section 3 is worth the time.
- Whether the signed-delay parse (`dwfc.5.8`) landed in `ffxi-dat`. It changes the expected Kuluu column in section 3.
- The exact door directory FourCC for zones 9, 54 and 79. The static note lists `pne4`, `1pba`, `2pbb`; the effects trigger-map note places `pne4` under `_i9x`. Step 0 of section 3 settles it.
- The LSB call that spawns a pet from a GM line. No survey has staged a pet; check the server console first.

### Findings (survey-131d-n540, static, no client run)

Pet spawn recipe (LSB `73e01519`, `build/lsb-server`; no `!spawnpet` command exists):
- `scripts/commands` has only `petgodmode` and `pettp`, which need a pet already. The route is `!exec` (permission 4) with the Lua binding `player:spawnPet(petId)` (`CLuaBaseEntity::spawnPet`, ids in `scripts/enum/pet_id.lua`).
- Line, 53 bytes: `!exec player:spawnPet(xi.petId.CARBUNCLE)`. Other ids: `FUNGUAR_FAMILIAR` (32), `SHEEP_FAMILIAR` (21), `HARE_FAMILIAR` (22), `WYVERN` (48), `AUTOMATON` (69, frame-dependent).
- Remove with `!exec player:despawnPet()`. The spawn is refused with a warning if the character already has a pet.
- Job gates in `petutils::LoadPet`: only WYVERN needs main job DRG (silent return otherwise). Avatars and spirits need SMN main or sub, else the pet is created at level 1. Jug pets (familiars) have no BST check in the C++ spawn; the level comes from `pet_list` min/max, and a zone level restriction below the pet's `minLevel` blocks it when `map.DESPAWN_JUGPETS_BELOW_MINIMUM_LEVEL` is set.
- Cheapest staging: `!changejob SMN 10` (or `!setplayerlevel`) then the CARBUNCLE line. For a job-free pet use FUNGUAR_FAMILIAR on any job. The character needs GM permission 4 for `!exec`; not verified for the trial characters.
- Not run on the server: the line is read from source only.

Door directory FourCCs from `zone-scheduler-stages` (`FFXI_DAT_PATH=build/game-installs/30261102_0`, runs without clients):
- Zone 9: `/d_ga/door/_i9x/pne4/pkid` (ROM3/0/8.DAT, 10 stages, ops 1,2x6,63,63,0). Directory FourCC `pne4` under `_i9x`; routine `pkid`.
- Zone 54: `/d_pa/effe/1pba/llll` (ROM4/0/7.DAT, 8 stages, op 0x3F delay 200 dur -820 and op 0x03 delay -1020 are the negative-delay stages). The directory is `1pba` under `effe`, not under a `door` node. Event keys in the zone event file are `2pb2`, `2pbk`, `2pb1`, `1pb2`.
- Zone 79: `/f_go/effe/pba2/2pbb/s004` (ROM4/0/32.DAT, 9 stages, last Particle `r8c1` has delay -1819). Directory `2pbb` under `pba2`. Event keys `2pc2`, `2pck`, `2pc1`, `2pb2`, `2pbk`, `2pb1`, `1pd2`, `1pb2`.
- Result: the static note holds. `pne4`, `1pba`, `2pbb` are the DoorId candidates; only zone 9 sits under a `door` node (`_i9x`). Zones 54 and 79 are `effe` nodes, so step 0 of section 3 must use the event-file key to map the actor to the directory.
