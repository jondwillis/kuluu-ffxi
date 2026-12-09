# Witness search for four open census gaps (survey-8d0c-w90, 2026-12-08)

Static research only. No game program, server or client was started.
Sources: event DATs of game install `30261102_0` (resolved through every `ROMn/VTABLEn.DAT` and `FTABLEn.DAT`, highest ROM first), the recomp of the pinned reference (pin `4cb22de`), the LSB scripts and data in `build/lsb-server`, and earlier repo evidence.
Scratch walkers live in `build/survey-8d0c-w90/` (git-ignored). Event and op indexes below count opcodes along a zero-state path (all work values 0) unless a note says otherwise.
Nothing here is a paired observation. Every gap stays in its current state.

## 1. Event weather change, 0xAE sub 0 (world-render)

Gap: "Event wind override (event opcode 0x97) and event weather change (0xAE sub 0) apply during the event and restore after it".

### What 0xAE sub 0 does (static reading)

- Layout, 6 bytes: opcode, sub 0, weather word, transition word. Both words are operand words (bit 15 selects a reference table entry).
- It asks the environment to change weather directly. It does not write the server weather globals that `reference_readback.py --weather` reports as `server`.
- The transition word is in Vana'diel seconds. The environment stores it multiplied by 60, so the new object's duration reads `offset x 60`. Real time is about `offset / 25` s.
- The tag table is the one in `docs/weather-generator-transition-observations-20261129.json` (0 fine, 1 suny, 2 clod ... 16 aura ... 19 dark).
- Tag resolution: the zone model DAT must hold `weat/<tag>`. Otherwise it falls back to `weat/suny`. If neither exists, nothing changes. A change to the tag the newest object already has also does nothing.
- Restore is not part of 0xAE. Only a later 0x78, a server weather packet (0x057) or a zone change brings the server weather back.

### Why the two earlier witnesses showed nothing

| Witness | Weather operand | Zone weather data | Result explained |
| --- | --- | --- | --- |
| Zone 17 event 32001 (also zones 19, 21) | 16 aura | clod, fine, mist, suny | Aura falls back to suny. The zone was already suny, so no change. |
| Zone 210 event 191 | 1 suny, offset 0 | suny present | The zone was already suny, so no change. |

Both p39 readouts (tag suny, unchanged for 26 to 40 s) agree with this reading.

### All shipped 0xAE sub 0 sites

59 uses in total. Grouped by zone (weather operand, transition):

- Zone 9 events 0 and 2: aura. Zone 9 holds neither aura nor suny, so the change cannot resolve.
- Zone 10 The Shrouded Maw (weat bliz, clod, dark, fogd, mist, snow): block `0x100a06c` events 0 and 2, clod, 90. Actor `0x100a06d` routine tag 6, dark, 240 (requested by master event 32001 and by `0x100a06c` events 0 and 4).
- Zones 17, 19, 21 event 32001: aura (see above).
- Zone 70 Chocobo Circuit: race events 427 to 497, clod, 1; other routines take the weather from work values.
- Zone 79 Caedarva Mire: actor `0x104f21b` tags 13 to 15 (thdr 900, rain 300, thdr 3600); event 21 of `0x104f21e` requests them only after about 94 text pages.
- Zone 85 La Vaule [S] (weat clod, fine, mist, rain, suny, thdr): actor `0x10552f7` tag 8 thdr 360 (requested by event 2) and tag 14 rain 180 (no caller found).
- Zone 90 Pashhow Marshlands [S] (same weather set as zone 85): actor `0x105a2ff` tag 6 thdr 240 (requested by event 2).
- Zone 210: tag 2 through event 209.
- Zone 277 Ra'Kaznar Turris: clod and fine, 60; no caller found.

The weather actors are blank-script NPC rows in LSB `npcs.yaml` (model 50 or 52, entity flags 2051). The event participant load brings them in.

### Ranked witnesses (GM `!cs` on a fresh character, no quest gate in the client)

1. Zone 10 event 2, The Shrouded Maw. Owner blocks `0x100a06c` and `0x100a070`, lead route, no master scene.
   - Op 6: 0x77 with hour 12 and weather 19 (dark). The 0x77 override is scored by its own row; it is noted here so the readout is read correctly.
   - Op 58, after 5 text pages: 0xAE sub 0, clod, transition 90.
   - Op 69: 0x78 restores the server weather. This is the only witness that sets and restores inside one event.
   - LSB trigger: CoP 3-5 Darkness Named, `onZoneIn` at Status 3. A GM `!cs 2` needs no mission state.
2. Zone 85 event 2, La Vaule [S]. 14 owner blocks, no master scene. Requests actor `0x10552f7` tag 8 at op 114 after one text page: thdr, transition 360.
   - No 0x78 on the zero path. The event weather should stay after the scene until a 0x057 or a zone change. That makes this the restore-gap witness.
   - LSB trigger: WotG mission Purple the New Black, `progressEvent(2, ...)` in zone 85.
3. Zone 90 event 2, Pashhow Marshlands [S]. 6 owner blocks. Requests actor `0x105a2ff` tag 6 at op 177 after 17 text pages: thdr, 240. 0x78 at op 266. No LSB trigger found.
4. Zone 10 event 32001 (master): requests the dark routine after 34 text pages and one menu.
5. Zone 79 event 21: too deep for a first run.

### Run steps and expected readout, witness 1

1. Hold a lock-server slot. `!zone 10`. Then `!setweather 3` (mist, a tag zone 10 holds, so the start state resolves).
2. `reference_readback.py --port P --weather`: newest tag `mist`, server tag 3.
3. `!cs 2`. Advance each text page. Read `--weather` after each page, or poll every 0.5 s.
4. Expected after op 6: newest tag `dark` if 0x77 moves the environment list (unverified).
5. Expected after op 58: newest tag `clod`, duration 5400 (90 x 60), about 3.6 s real. Server fields stay mist and 3, so `tag` and `server.tag` differ.
6. Expected after op 69 and after the scene: newest tag back to `mist`, server fields unchanged.
7. Kuluu: `env.weather` reads `not_modelled`. Score the weather leg `different`, `needs-fix` under `kuluu-next-f6s0.67.12`, unless Kuluu models it by then.

Witness 2 steps: `!zone 85`, `!setweather 1` (suny), `!cs 2`. Expected: newest tag `thdr`, duration 21600 (about 14.4 s), after one page. It should still read `thdr` 10 s after the scene.

## 2. Event actor render flags, blink, speech-frame stop and event-model swap (npc)

Gap: "Event actor render flags, blink, speech-frame stop and event-model swap (event opcodes 0x2F to 0xC0 set) change the actor as in the reference".

Every unpaired branch has shipped uses. No branch is an exclusion candidate. 0x74 stays excluded by the earlier user decision.

### Readout per branch (static reading of the pinned image; interoperability contract, unchecked live)

The actor record words are the ones `reference_readback.py --actor-flags` already returns (`words.0x120` to `words.0x12c`). Ten of the twelve branches change one of those words. Most handlers act only when the target record has `+0x120` bit `0x200` set. That bit reads as "model loaded".

| Op | Target | Change | Readout |
| --- | --- | --- | --- |
| 0x2F | named actor | `+0x120` bit `0x80000` from the sub byte | `--actor-flags` |
| 0x61 | event actor | `+0x128` bit `0x1` from the sub byte | `--actor-flags` |
| 0x7B | named actor, loaded | clears `+0x12C` bits `0x300` and sets the u16 at `+0x148` to `0xFFFF` (speech frame stop) | `--actor-flags` for `+0x12C`; `+0x148` needs a new field, or `NpcSpeechFrame` from the control entity |
| 0x7C | named actor, loaded | `+0x128` bit `0x20000` from the sub byte | `--actor-flags` |
| 0x81 | named actor, loaded, with a model object at `+0xA0` | byte `+0x8B4` of the model object becomes 1 when the sub byte is nonzero, else 0 (blink control) | not readable yet; needs a new readout field |
| 0x84 | event actor | sets `+0x12C` bit `0x1`; the next frame update acts once and clears it | `--actor-flags`, but a single read will likely miss it |
| 0x86 | named actor, loaded | `+0x12C` bit `0x8` from the sub byte | `--actor-flags` |
| 0x95 | event actor | sets `+0x12C` bit `0x80000`, writes the variant (operand and 3) into bits `0x300000`, then reloads the model | `--actor-flags`, plus `CostumeId` and the drawn model |
| 0x96 | event actor | clears `+0x12C` bit `0x80000`, then reloads the model | `--actor-flags`, plus the drawn model |
| 0xA4 | event actor | `+0x12C` bit `0x4000000` from the sub byte | `--actor-flags` |
| 0xA5 | event actor | `+0x12C` bit `0x800` from the sub byte | `--actor-flags` |
| 0xC0 | event actor | `+0x12C` bit `0x1000` from operand bit 0 | `--actor-flags` |

Provenance: pinned recomp `4cb22de`, event opcode handlers reached through the event dispatch stubs. The 0x7B, 0x81, 0x95 and 0x96 rows are new in this survey. The other rows repeat `docs/event-vm-opcodes-remaining-runsheet-survey-67d9-w45-20261206.md`.

### Witness per branch

Index = actor id and `0xFFF`. "Normal" means LSB spawns the NPC at zone-in, so the slot can be read before the event.

| Op | Witness | Where on the path | Notes |
| --- | --- | --- | --- |
| 0x2F | Zone 273 event 7, actors `0x11111cc` and `0x11111cb` (index 460, 459) | ops 5 and 6 of 135 | Kept from w245. Alternative: zone 53 event 325, block `0x1035040` (index 64), op 0 of 3, single owner |
| 0x61 | Zone 26 event 544, master | sub 0 at op 7, sub 1 later (set then clear) | Kept from w245. Alternative: zone 102 event 223, block `0x10662cb` (index 715), op 0 of 3 |
| 0x7C and 0x81 | Zone 50 event 3036, Cacaroon `0x10320ec` (index 236), normal NPC, single owner | 0x81 sub 0 at op 3, 0x7C sub 0 at op 4; after 4 text pages 0x81 sub 1 at op 18 and 0x7C sub 1 at op 19 | New. Set and restore in one short event. Better than zone 87 event 164, whose 0x7C and 0x81 sit behind the dialog wait seen in p39 |
| 0x7B | Zone 241 event 524, Perih Vashai `0x10f1076` (index 118), normal NPC, single owner | op 0 of 8, then 2 text pages | New. Read `+0x12C` and the speech frame before and after `!cs 524` |
| 0x84 | Zone 233 event 0, Claidie `0x10e9006` (index 6) | op 0 of 3, master scene | Kept from w245. Poll `--actor-flags` as fast as the port allows; the bit lives for one frame update |
| 0x86 | Zone 230 event 510, Glenne `0x10e6020` (index 32), normal NPC, single owner | op 0 of 29, sub 0 on Glenne herself | New. LSB: quest A Sentry's Peril start, so a fresh character also reaches it by Talk. Second witness: zone 252 event 189 |
| 0x95 and 0x96 | Zone 252 event 189, Ryoma `0x10fc03a` (index 58), normal NPC, single owner | 0x96, 0x95 sub 3 and 0x86 in one event (w245) | Kept. Expected `+0x12C` bit `0x80000` with bits `0x300000` set at 0x95, cleared at 0x96; model reload visible |
| 0xA4 | Zone 87 event 19, Gumbah and Garlbrei (index 453, 576) | op 0 of 1 | Kept. Alternative: zone 238 event 886, Leepe-Hoppe `0x10ee030` (index 48), op 2 |
| 0xA5 | Zone 245 event 10050, Klafaan `0x10f50bb` (index 187) | op 0 of 2 | Kept |
| 0xC0 | Zone 165 event 32000, block `0x10a5119` (index 281) | op 0 of 1, operand 1 (set) | Kept |

Visible effect: none of these bits had a named visible effect in p39 frames. The scored state is the flag word, as for 0x33, 0x92 and 0x94. 0x95 and 0x96 reload the model, so their frames may show a costume change. 0x7B stops the talk motion. 0x81 changes the blink.
Kuluu reads `not_modelled` for every flag field, so each branch is expected to score `different`, `needs-fix` under `kuluu-next-f6s0.67.16`.
Readout work before the run: add `+0x148` (u16) and the model byte `+0x8B4` behind `+0xA0` to `--actor-flags`. Without them, 0x7B can still be scored from `+0x12C`, and 0x81 only from frames.

## 3. Release delay for rod break, monster and fsh7-9 results and other races (craft)

State on 2026-12-08: `kuluu-next-f6s0.29.20` is closed (fix `4a9e7dd6` on main). Forced 59 and 61 (Leg B) and the Galka M spot check (Leg D) are scored matched (survey-131d-w478). The fsh7-9 clause needs no trial (w257 static).
No leg waits for f6s0.29.20 any more. Two legs remain, and both can run now.

### Runsheet entry, Leg A: natural rod break (59), Kuluu re-trial

- Build: any Kuluu build from `main` at or after `96a5f0e70` (rod break 4.85 s) and `4a9e7dd6`. Record its sha256 and HEAD. Copy it out of the build tree and pass `run-client.py --executable`.
- Staging (r23): Hume M, West Ronfaure bank, Willow rod 17391, Little Worm 17396, fishing skill 200. Rod 17391 rank 0 for rod breaks (w44: 5 breaks in about 120 casts). Revert the rod fixture after the leg.
- Drive: `kuluu_fish_bot.py --left left --right right` (Standard) or `--left numpad4 --right numpad6` (Compact 2). Enter at fish_hp 0.
- Measure: result 59 to status 0 from the agent `self_server_status`. Also record the c2s 0x110 mode 4 time.
- Reference cells exist (natural 59 idle 4.88 to 5.35 s). No reference run is needed.
- Accept: n of 3 or more, each within 0.5 s of the reference mean. Expected Kuluu 5.2 to 5.35 s.

### Runsheet entry, Leg C: natural monster (61), no-Release packet check

- Make a natural 61 likely: lock-server slot, `python3 scripts/synthetic_provider.py local N fishing-stage apply --mobid 17186819`. It raises one `fishing_mob` row above the fish rows and restarts the map. The p16, p21 and p23 casts ran without it and saw no natural 61 in about 120 casts.
- Reference: packet tap on. `reference_fishing_arrow_clock.py --enter-after-zero-ms 1000` so Enter reaches the catch attempt. Do not use `--enter-after-hook-ms` (it ends as 60).
- Kuluu: server-side packet log or agent packet log on. Same bot as Leg A.
- One natural 61 per client is enough for the packet contract. Kill the monster after each 61: `!exec for i=17186817,17186821 do local m=GetMobByID(i) if m then m:setHP(0) end end`.
- Expected on both: status 61, status 0 about 2.8 s later from the server, and no c2s 0x110 mode 4 after the 61.
- If Kuluu sends mode 4, file a `needs-fix` packet difference against `kuluu-next-dwfc.2.5` (f6s0.29.20 is closed).
- Cleanup: `fishing-stage revert`, then restart the map.

### 2026-12-08 deterministic fixture for Legs A and C (survey-8d0c-w97)

The w93 run (`docs/fishing-release-survey-8d0c-w93-20261208.json`) saw no natural 59 or 61 in about 20 casts.
Cause: LSB reads `fishing_mob.rarity` only for NM rows, and `fishing-stage apply --mobid` also set `areaid` 1. The plain Land_Crab row kept a monster weight of 15 to 30.
`fishing-stage` now has three new targets (`docs/synthetic-provider.md`, Forced fishing results). Each refuses outside `local N`, and each has a `revert`.
`monster` stages the zone 100 rows as quest NMs that the character has accepted, so about 90 percent or more of casts hook a crab. A won fight then ends in 61.
`rodbreak` turns on the new shim module `synthetic_fish_result.cpp`. The rod break comes from LSB's own code, but the roll is forced: label the 59 "LSB rod break, shim-forced roll".
`prep` frees 10 slots, fills the bait to 99 and adds 2 x 99 bait and 3 spare rods.
Only unit tests and dry runs cover these targets. The new image is not built, and no slot has run them yet.
Exact commands (N is the slot that `acquire` prints; each NAME is a character that is logged out):

```sh
python3 scripts/hub_push.py --sync
python3 scripts/synthetic_provider.py build-image xi-survey-shim:73e01519-fr1    # once per host; full amd64 LSB build
XI_SURVEY_SHIM_IMAGE=xi-survey-shim:73e01519-fr1 python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --from trial --note kuluu-next-dwfc.2.5
python3 scripts/synthetic_provider.py local N fishing-stage apply prep --char NAME --dry-run
python3 scripts/synthetic_provider.py local N fishing-stage apply prep --char NAME            # once for each client character
python3 scripts/synthetic_provider.py local N fishing-stage apply monster --char NAME1 --char NAME2   # Leg C; restarts the map
#   log in, cast; after each 61: !exec for i=17186817,17186821 do local m=GetMobByID(i) if m then m:setHP(0) end end
#   log both characters out
python3 scripts/synthetic_provider.py local N fishing-stage revert monster                    # restarts the map
python3 scripts/synthetic_provider.py local N fishing-stage apply rodbreak                    # Leg A; no restart
#   log in, win each fight; every won fight ends in 59. Equip a spare rod after each: /equip range "Willow Fishing Rod"
python3 scripts/synthetic_provider.py local N fishing-stage revert rodbreak
#   log both characters out
python3 scripts/synthetic_provider.py local N fishing-stage revert prep --char NAME            # once for each character
python3 scripts/synthetic_provider.py local N lock release
```

If `apply rodbreak` refuses, the slot runs an image without the module label. Release the slot, then build and acquire with the new tag.
Check the map log for `[SYNTHETIC FISH RESULT]` at each fight start. If `build-image` fails on the new module, mark Leg A blocked with the compiler error and run Leg C alone.

## 4. Monster rearing: creature growth (activities)

Gap: "Monster rearing: choose a creature and parenting style, then observe its growth".

Decision: growth and creature effects can be produced on a local server with a synthetic overlay. No time skip and no DB value is needed. Retail-only or exclusion is not required.

### Reasoning

- The client has no growth clock and no rearing state (static triage survey-e1c4-wm). Everything the player sees about growth arrives from the server in two ways:
  1. The parameters of the Breeding Monster events. Actors 17924233 to 17924237 own events 1076 to 1080 (Talk menu) and 1081 to 1085.
  2. The Breeding Monster NPC model, sent in the normal entity update.
- LSB has no rearing state and no handler (no Chacharoon or Breeding Monster script). A time skip changes nothing because no server code grows anything.
- `npc:setModelId(id)` exists in LSB and marks the look for an entity update. The yaml rows already use model 340, which is the LSB sheep model (pool Pet_Sheep_Familiar). Karakul is 341 (pool Wild_Karakul).
- So an overlay can show any species, stage, mood, contentment and growth level at once. A real day-by-day growth sequence is server behaviour and outside client fidelity.

### Event 1076 parameter contract (static reading of the event DAT, zone 280 dialog `ROM/303/32.DAT`)

Talk menu 8709 or 8710: Nothing, See how the critter's doing, Interact with the beast, Give the creature a name, (Change focus,) Collect items.
"See how the critter's doing" builds its lines from the start parameters:

| Field | Source | Line |
| --- | --- | --- |
| Species and stage index | p1 bits 0-7 | Index below 30: 8754 list (1 Lamb, 2 Sheep, 3 Karakul, ...); 30 to 59: 8755 list; 60 and up: 8756 list |
| Contentment | p1 bits 8-15, divided by 50, capped at 4 | 8721 to 8717 |
| Mood | p1 bits 16-23, divided by 50, capped at 4 | 8716 to 8712 |
| Flags | p1 bits 24-31 | bit 0 selects the darkened-heart branch (8736 to 8738) or the normal menu; probe both |
| Growth level | p2 bits 16-18 (0 to 7) | 8723, star row |
| Menu hide mask | p4 | ORed into the 8709 hide mask; use 0 |

The creature name in `<1c>` lines comes from the event string parameters.

### Steps

1. Lock-server slot. Add an overlay for Breeding Monster 17924233 (index 137) beside the Chacharoon overlay. Its yaml row has no `script` key; add one in the slot copy of `npcs.yaml` and revert it afterwards.
2. Talk handler: `player:startEvent(1076, 0, p1, p2, 0, 0, 0, 0, 0)` with p1 and p2 from local variables (presets as for `synS`).
3. Reveal the actor after each zone-in and map restart. `mog_garden.lua` hides every garden NPC at init.
4. Presets: stage 1 (Lamb), 2 (Sheep), 3 (Karakul); growth 0, 3, 7; mood and contentment 0, 100, 200; flags 0 and 1.
5. Model: `!exec GetNPCByID(17924233):setModelId(341)` between presets, to show the stage change on the pen creature.
6. Pair both clients per preset: capture the lines and the model, read the entity model through `state` on Kuluu and the control entity on the reference.

The hold-timing defect `kuluu-next-f6s0.18.61` stays the gap's `needs`. This plan only removes "not producible" from the growth clause.
