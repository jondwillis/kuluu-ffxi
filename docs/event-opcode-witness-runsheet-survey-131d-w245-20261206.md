# Event VM opcodes: one paired witness per census gap (kuluu-next-f6s0.67)

Author: survey-131d-w245, 2026-12-06. File-only research. No client, server or lease was used.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`. Kuluu: baseline menu profile, 30 FPS cap.
Status: static evidence. Each witness is a hypothesis until a pair shows its effect.

## Method

- Source: every event entry of every zone event DAT in `build/game-installs/30261102_0`.
- Decoder: a control-flow walk from each entry offset, not a linear sweep. It follows jumps `0x01 0x02 0x1A 0x3E 0x44` and stops at `0x00 0x1B 0xCA 0xCB`.
- Widths: Kuluu `OPCODE_META`, with two corrections read from the reference handlers (dispatcher `f_100bc280`, jump table `0x100bc960`):
  - `0x60`: subs 0 and 1 are 4 bytes, sub 2 is 6 bytes, other subs are 2 bytes.
  - `0xAE`: subs 0 to 8 are 6, 8, 8, 8, 8, 10, 6, 10 and 6 bytes (sub table `0x100bb990`).
- Coverage: 261 event entries did not decode and are left out. No witness below comes from one of them.
- "Op k of n" is the position of the opcode among the n reachable ops, in offset order. Early ops fire within the first second.
- Scratch tools: `build/survey-131d-w245/` (not committed).

### Routes

| Route | Meaning | How the event starts |
| --- | --- | --- |
| master | The zone master block (`0x7ffffff0`) holds the id | Bare `!cs <id>` |
| master scene | The master holds the id; the opcode is in an NPC block with the same id, which runs in the same scene | Bare `!cs <id>` |
| sole | Exactly one NPC block holds the id | Bare `!cs <id>`, or the NPC talk trigger where LSB has one |
| lead | Several NPC blocks hold the id; one block carries the scene | Bare `!cs <id>` |

Bare `!cs` sends the player as the event actor. Kuluu then resolves the block in `ffxi-dat` `block_for_event`.
Evidence for the sole and lead routes on the reference: bare `!cs 10098` in zone 243 ran the Pherimociel lead block after a clean login ([w241](event-10098-ru-lude-bare-cs-airship-paired-survey-131d-w241-20261207.json)).
After another event in the same session, the reference started nothing (kuluu-next-f6s0.67.9). Log in fresh before each sole or lead witness.

### Actor check

Many witnesses act on an event actor that LSB may not spawn. Before the event line, read the slot on the reference:
`python3 scripts/reference_readback.py --port P --actor-flags --index 0xNNN`. An empty slot makes the witness inconclusive. Use the alternate.

### Common steps

Use the common method of [the w45 runsheet](event-vm-opcodes-remaining-runsheet-survey-67d9-w45-20261206.md) section 0: capacity gate, lock lease, `run-reference.py`, `run-client.py --menu-profile baseline`, `pair_drive.py`.
GM lines go 2 s apart through `pair_drive.py chat`. After `!zone Z`, wait for `zone.id==Z` on the reference, then 12 s.
Capture at +1, +3 and +6 s after the event line, then at each dialogue stop until the event ends. Read `state --path menu` and `state --path chat` each time.
Reference fields by control `lua`: `xi.game.entity(i, 'Heading' | 'MovementSpeed' | 'Render' | 'NpcSpeechFrame' | 'CostumeId' | 'NameColor' | 'Mou4')` (names from `host/addons/game_fields.inc`).
Kuluu `pair_drive state --scene` gives entities (id, name, model, pos, anim) only. Kuluu reads `not_modelled` for `env` and `actors`.

## Witness table

| Opcode | Owning Bead | Zone | Event and block | Route | Op k of n | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| `0x97` wind | .6 | 231 Northern San d'Oria | 9, master | master | 15 of 29 | Alternates: zone 245 event 9 (13 of 33), zone 233 event 44 (9 of 36), zone 50 event 72 (10 of 32) |
| `0xAE` sub 0 weather | .6 | 17 Spire of Holla | 32001, master | master | 476 of 516 | Weather operand from refs: 16, second operand 120. Fast alternate: zone 210 event 191 (lead `racetest`, 3 of 83, weather 1) |
| `0xD9` SE limit | .8 | 102 La Theine Plateau | 227, lead `0x10662fc` | lead | raise 9 of 938; `d9 01` at 915 | 11 other blocks run one `0x92` each. Alternates: zone 126 event 66 (61 and 481 of 488), zone 153 event 30 (84 of 175) |
| `0xD3` motion queue | .1 | 273 Woh Gates | 7, lead `Dummy` `0x11111ca` | lead | about 91 of 135 | Target actor `0x11111cb` (Arciela, index 459). Alternates: zone 243 event 10244 (Iroha, 427 of 713), zone 80 event 184 (Lilisette, 158 of 492) |
| `0xD8` rotation | .1 | 244 Upper Jeuno | 10235, `0x10f4104` | sole | subs 1, 2, 3 at 18 to 20 of 24 | Own actor, index 260. Angles from work locals 3 to 5. Alternate: zone 181 event 3 (sole, 6 of 30) |
| `0xAE` sub 1 name colour | .1 | 237 Metalworks | 923, lead `0x10ed0c4` | master scene | first at 41 of 267 | Targets actors `0x10ed0b9` to `0x10ed0bd` (index 185 to 189), operand refs 0 |
| `0xAE` subs 3, 4 | .1 | 50 Aht Urhgan Whitegate | 3112, NPC `0x1032147` | master scene | 663 and 669 of 1451 | Alternate: event 3139 (TOAU mission 45 progressEvent, 75 of 264) |
| `0xAE` subs 5, 6 | .1 | 284 Celennia Memorial Library | 7, lead `0x111c01d` | lead | sub 5 at 65, sub 6 at 82 of 95 | Sub 5 links `0x111c00f` (Andreine, index 15) to `0x111c020` (index 32). Sub 6 unlinks `0x111c020` |
| `0xAE` subs 7, 8 | .1 | 290 Desuetia Empyreal Paradox | 100, lead `0x112201a` | lead | sub 7 at 27, sub 8 at 29 of 46 | Only use in the sweep. FourCC `evc1` on the own actor and `0x112201b` |
| render set `0x92 0x94 0x7B 0x81 0x7C` | .7 | 87 Bastok Markets [S] | 164, master | master | 6, 11, 15, 29, 30, 33, 34 of 62 | All on Engelhart `0x10571d1` (index 465). LSB: WOTG quest Fires of Discontent `progressEvent(164)` |
| `0x2F` (+`0x92 0x94`) | .7 | 273 Woh Gates | 7 (same as `0xD3`) | lead | 5 and 6 of 135 | On `0x11111cc` and `0x11111cb` |
| `0x33` operand 1 | .7 | 102 La Theine Plateau | 205, Carbuncle `0x1066284` | master scene | 0 of 2 | Index 644. Master runs `0x92`, `0x94` on `0x1066294` at 3 to 5 of 101 |
| `0x84` | .7 | 233 Chateau d'Oraguille | 0, Claidie `0x10e9006` | master scene | 0 of 2 | Index 6. The master also runs `0x97` at 11 of 150 |
| `0x86` `0x95` `0x96` | .7 | 252 Norg | 189, Ryoma `0x10fc03a` | sole | `0x96` 8, `0x95` sub 3 at 25, `0x86` 31 of 35 | Index 58. LSB: quest Bugi Soden `progressEvent(189)` on completion |
| `0x61` | .7 | 26 Tavnazian Safehold | 544, master | master | sub 0 at 9, sub 1 at 27 of 157 | `0x2F` at 11 |
| `0xA4` | .7 | 87 Bastok Markets [S] | 19, Gumbah `0x10571c5` and Garlbrei `0x1057240` | master scene | 0 of 1 | Same zone as event 164 |
| `0xA5` | .7 | 245 Lower Jeuno | 10050, Klafaan `0x10f50bb` | master scene | 0 of 2 | Alternate: event 86, block `0x10f5004`, 4 of 14 |
| `0xC0` | .7 | 165 Throne Room | 32000, block `0x10a5119` | master scene | 0 of 1 | Shadow Lord block `0x10a50fd` runs `0x2F` at 1 |
| `0x93` open and close | .3 | 37 Temenos | 1037, Temenos Furnace `0x1025200` | sole | open 0, close 3 of 30 | p105 saw the open card on the reference only. The close (refs 0) follows the first dialogue stop |
| `0xA8` sub 0, map present | .4 | 111 Beaucedine Glacier | 516, Ethereal Junction `0x106f1aa` | sole | 0 to 5 of 6 | Six `0xA8` sub 0 on map 111, markers from refs. Alternate: zone 102 event 7012 (Nickael, 9 of 12, map 102, marker from work local 0) |
| `0xB9` marker edit | f6s0.67 | 238 Windurst Waters | 960, Zelala `0x10ee10f` | sole, NPC talk | 14 to 40 of 144 | 27 edits on maps 238, 239 and on, markers 1 to 8, after a branch at op 12. Alternate: zone 50 event 5065 (Hugo) |
| `0xA2` scheduler wait | f6s0.67 | 11 Oldton Movalpolos | 55, Twinkbrix `0x100b107` | sole, NPC talk | 17 of 31 | Waits on scheduler `main` of the own actor, after a `0x9F`. Alternate: zone 144 event 32000 (master) |
| `0x60` sub 2 spawn | f6s0.67 | 51 Wajaom Woodlands | 518, lead `0x10332de` | lead | 14 of 145 | FourCC `sta1`. Alternate: zone 280 event 1087 (master, 214 of 883, FourCC `i0on`) |
| `0xAD` actor action | .5 | 230 Southern San d'Oria | 32712, Moogle `0x10e620f` | sole | 22, 31, 40 of 46 | Index 527, not the Mog House Moogle (index 141). Alternate: zone 231 event 32741 (Charmealaut, 15 of 50) |

## Per-witness steps and readbacks

Each item lists the GM lines after the common setup. "Ref" and "Kuluu" give the readback on each client.

### 1. `0x97` wind, zone 231 event 9

- Steps: `!zone 231`, wait, read the baseline, `!cs 9`, read during the event, end it, read again.
- Ref: `reference_readback.py --wind` or `pair_drive state --path env`. Expect `saved.active` 1 during the event and the saved pair back after it.
- Kuluu: `env.wind.*` reads `not_modelled`. The row stays different until Kuluu models wind.

### 2. `0xAE` sub 0 weather, zone 17 event 32001

- Steps: `!zone 17`, wait, `!cs 32001`. The opcode is near the scene end; capture at each late dialogue stop.
- Ref and Kuluu: frames of the sky before and after op 476. Weather 16 should be visible.
- Alternate zone 210 event 191: `!zone 210`, `!cs 191`. Four blocks hold 191; the block the reference picks is not established.

### 3. `0xD9` sound-effect limit, zone 102 event 227

- Staging: as fixture `event-vm-sfxlimit-ev974-z230`. Reference on `xi-ref-audio` with `FFXI_SOUND_LOG=1 --silent-audio`. Kuluu with `--sound`, master volume 0.
- Steps: `!zone 102`, wait, `!cs 227`. The raise fires within the first second.
- Ref: `reference_readback.py --se-concurrency` at +2 s and after the event. Read `d9 01` at op 915 as the restore case. This meaning is not verified.
- Both: `scripts/audio-event-log.py --peak-concurrent` on each sound log.

### 4. `0xD3` motion queue and `0x2F`, zone 273 event 7

- Steps: run the actor check for index `0x1cb` and `0x1cc`. Then `!zone 273`, wait, `!cs 7`.
- Ref: `xi.game.entity(459, 'MovementSpeed')` and position before and after the `0xD3` stop. Read `Render` for 459 and 460 at +1 s for `0x2F`.
- Kuluu: `state --scene` entity rows for Arciela (position and anim), plus frames.
- Alternate zone 243 event 10244: use a fresh login, `!zone 243`, `!cs 10244`. Target is Iroha, index 315.

### 5. `0xD8` rotation, zone 244 event 10235

- Steps: actor check for index `0x104`. Then `!zone 244`, wait, `!cs 10235`. In a second login, `!cs 10235 0 0 0 64 128 192`.
- The second line tests whether the event parameters reach work locals 3 to 5. That mapping is not verified.
- Ref: `xi.game.entity(260, 'Heading')` before and after the event.
- Kuluu: no heading field in the scene state. Compare frames of the actor.

### 6. `0xAE` subs 1 to 8

- Sub 1, zone 237 event 923: actor check for index 185 to 189, `!zone 237`, `!cs 923`. Ref: `NameColor` of those slots. Kuluu: frames of the name plates.
- Subs 3 and 4, zone 50 event 3112: `!zone 50`, `!cs 3112`. Long scene. Ref: `Mou4` (+0x168) of the target slot. Kuluu: frames.
- Subs 5 and 6, zone 284 event 7: `!zone 284`, `!cs 7`. Ref and Kuluu: frames of Andreine and actor 32 at ops 65 and 82.
- Subs 7 and 8, zone 290 event 100: `!zone 290`, `!cs 100`. No game field covers +0x20c. Compare frames.

### 7. Render set, zone 87 event 164 (and the single-op witnesses)

- Steps: actor check for index `0x1d1`. Then `!zone 87`, wait, `!cs 164`.
- Ref: `reference_readback.py --actor-flags --index 0x1d1` at +1 s and at each stop. Read `NpcSpeechFrame` of 465 for `0x7B`.
- Kuluu: `state --path actors` reads `not_modelled`. Compare frames for blink, talk motion and visibility.
- Single-op witnesses use the same readback with their own index: `0x33` zone 102 event 205 (644), `0x84` zone 233 event 0 (6), `0xA4` zone 87 event 19 (453 and 576), `0xA5` zone 245 event 10050 (187), `0xC0` zone 165 event 32000 (281), `0x61` zone 26 event 544 (own actor).
- `0x95`, `0x96` and `0x86`, zone 252 event 189: actor check for index `0x03a`, `!zone 252`, `!cs 189`. Ref: `CostumeId` and the entity model of index 58. Kuluu: entity `model` of Ryoma.

### 8. `0x93` item card, zone 37 event 1037

- Steps: `!zone 37`, wait, `!cs 1037 10018 10019 10022` (the p105 line). Capture, press Enter once, capture again.
- Ref: the card with "Alabaster core" shows before the first Enter and is gone after it. `state --path menu` at both points.
- Kuluu: same two reads. Alternate event 1036: open at 0, close at 7.

### 9. `0xA8` map open with a map present, zone 111 event 516

- Steps: `!addallmaps`, `!zone 111`, wait, `!cs 516`.
- Ref and Kuluu: `state --path menu` and frames. Expect the zone 111 map window, not the no-map line of zone 102 event 210.
- Event 210 takes its map from zone work 4, which bare `!cs` does not set. Event 516 uses map 111 from refs.
- Record the added map key items on the Bead. Remove them if the characters must stay clean.

### 10. `0xB9` marker edit, zone 238 event 960

- Steps: `!addkeyitem MAP_OF_THE_WINDURST_AREA`, `!zone 238`, `!pos 169.855 -0.295 -3.238 238`, talk to Zelala (LSB `npcs/Zelala.lua`).
- The edits sit behind a branch at op 12. One menu choice may be needed. Record which choice runs them.
- Ref and Kuluu: open the map of zone 238 after the event and capture the marker list.
- Alternate: `!addkeyitem MAP_OF_AL_ZAHBI`, `!pos -81.001 0.000 -68.500 50`, talk to Hugo (event 5065).

### 11. `0xA2` scheduler wait, zone 11 event 55

- Steps: `!zone 11`, go to Twinkbrix with `!gotoname Twinkbrix`, talk (LSB `npcs/Twinkbrix.lua:85`). The wait follows the dialogue choices.
- Ref and Kuluu: time from the last choice to the next prompt, and frames of the own actor while the event holds.

### 12. `0x60` sub 2 spawn, zone 51 event 518

- Steps: `!zone 51`, wait, `!cs 518`.
- Ref and Kuluu: `state --scene` entity list before and after op 14, plus frames. Look for a new effect or prop at the own actor.

### 13. `0xAD` actor action, zone 230 event 32712

- Steps: actor check for index `0x20f`. Then `!zone 230`, wait, `!cs 32712`.
- Ref and Kuluu: entity row of index 527 (position and anim) at +1, +3 and +6 s, plus frames.
- This isolates `0xAD` from Ru'Lude Gardens event 104 (kuluu-next-f6s0.67.5).

## No reachable witness

- `0x91` speed base: no use in any decoded event entry.
- `0x60` subs 0 and 1: no use. Only sub 2 appears (24 events).
- `0xAE` sub 2 (name colour reset): no use.
- `0xA8` sub 1 (reset without opening): no use.
- `0x74` (render set): no use.
- An opcode with no use cannot change any shipped scene. Score it from the handler reading, or mark it unreachable in the census.

## Earlier witnesses refuted by the control-flow walk

- Zone 237 event 857 (fixture `event-vm-wind-ev857-z237`) holds no `0x97`.
- Zone 230 event 974 (fixture `event-vm-sfxlimit-ev974-z230`) holds no `0xD9`.
- Zone 243 event 10098 (fixture `event-vm-motion-ev10098-z243`) holds no `0xD3`.
- Zone 143 event 60 (fixture `event-vm-renderflag-ev60-z143`) holds `0x33` with operand 0, a clear. It shows nothing new on a visible actor.
- The registry fixtures were not changed. A worker that uses this runsheet should repoint them.

## 0xAD replacement witness (w270)

Author: survey-131d-w270, 2026-12-06. File and database research only. No client was launched.

### Finding

The w266 failure has two different causes.

- Event 32741 (index 392, id `0x10e7188`, zone 231) has no row in any LSB `npcs.yaml`. LSB never spawns it. Drop it.
- Event 32712 (index 527, id `0x10e620f`, zone 230) is a real LSB NPC. The w266 readback most likely failed on distance. The trial database `npc_list` holds no rows for zone 230. The yaml holds them.
  The client lists only actors near the player, and the `!zone 230` arrival point is far from the actor.

### Spawn evidence

- Source: `vendor/server/data/zones/southern_san_doria/npcs.yaml`, the LSB zone NPC data. `npc_list` (local SQL and the trial database) covers only 21 zones (55, 56, 60, 63, 66, 69, 73 to 77, 86, 93, 118, 129, 183, 259, 264, 271, 287) and the instance zones 1000 to 1032. Do not use it as the spawn check for open zones.
- `17719823` (`0x10e620f`): script Moogle, model 82, at (16.005, 2.101, 11.928), heading 31. No `status` line, no `content` tag, so it is a normal NPC.
- Index 527 is the low 12 bits of the id. It is not the Mog House Moogle (`17719437`, index 141).
- Scan: all 378 `(zone, event, actor)` triples that hold `0xAD` were checked against the yaml ids of every zone (37870 NPCs). The scan scratch lives in `build/survey-131d-w245/` (not committed).

### Witness A (first choice): zone 230 event 32712, with `!pos`

- Event 32712, block `0x10e620f`, sole route. `0xAD` at ops 22, 31 and 40 of 46.
- Steps, fresh login on the reference:
  1. `!zone 230`, wait for `zone.id==230`, then 12 s.
  2. `!pos 16 2.1 14 230` (same-zone move only, 2 yalms from the actor). Wait 5 s.
  3. Actor check: `python3 scripts/reference_readback.py --port P --actor-flags --index 0x20f`. The slot must be loaded. An empty slot after this means the distance theory is wrong. Then use Witness B.
  4. `!cs 32712`. Capture entity row of index 527 (position, anim) at +1, +3 and +6 s, then each dialogue stop.
- On Kuluu, `state --scene` must list id `17719823` before the `!cs` line.

### Witness B (talk-triggered, second choice): zone 230 Ephemeral Moogle

- Event 3549, Ephemeral Moogle (`0x10e62cc`, `17720012`, index 716), sole route. `0xAD` at ops 164 and 194 of 272.
- The yaml row: script `Ephemeral_Moogle_Leather`, at (-185.750, -2.000, -3.860), heading 194, `status: normal`, `content: soa`.
  The `soa` tag is the one open risk: the actor check below decides it.
- LSB `ephemeral_moogle.lua` `ephemeralMoogleOnTrigger` runs `startEvent(3549, ...)` on talk. Event 3550 is the trade event (`0xAD` at op 36 of 73).
- Steps: `!zone 230`, wait, `!pos -185 -2 -1 230`, wait 5 s. Actor check on index `0x2cc` (716). Then target the Moogle and talk (reference: control `action` with the id; Kuluu: Tab, Enter). Bare `!cs 3549` is the fallback.
- The same row of Ephemeral Moogles exists in zones 231, 234, 235, 238, 241 and 280.

### Further alternates (all in the yaml with `status: normal`)

| Zone | Event | Actor | Ops | Note |
| --- | --- | --- | --- | --- |
| 243 Ru'Lude Gardens | 10195 | Nomad Moogle `0x10f3075` (index 117), at (10.0, 2.45, 121.9) | `0xAD` at 25, 36, 47, 58 of 68 | Talk event, 2 owners. Not Ru'Lude event 104 |
| 243 | 10129 | Magian Moogle Orange `0x10f30ea` (index 234) | 41 of 84 | Nearby NPCs at about (-12.8, 2.5, 118) |
| 285 | 15 | Suibhne `0x111d015` | 11 of 16 | Short event. Zone 285 access is unchecked |

### Fixture plan if the actor check fails on both witnesses

For zone 231 event 32741 (no server actor), place the actor by packet.

- Base fixture: `turnclip-0x00e-spawn-2712` (s2c 0x00E, model 2712, ActIndex 1000, id 17740776, zone 235). Render a copy with `python3 scripts/synthetic_provider.py render turnclip-0x00e-spawn-2712 --name actor-0xad-392 --set ...`.
- Required field changes: the NPC unique id `0x10e7188` (`17722760`), ActIndex 392 (`0x188`), and a model that real NPCs use (`--set 50:u16=<model>`, for example 82 as the Moogle). Offsets follow `scripts/ak76_00e_packets.py`.
- Run in zone 231 only: `inject-command actor-0xad-392`, wait 3 s, then `!cs 32741`. The event block is `0x10e7188` in zone 231, so the actor must exist in both clients.
- Cost: this is a synthetic provider row. Score it as "synthetic provider (not LSB-produced behaviour)".

## 0xA8 map-present and 0xA2 wait isolation (w274)

Author: survey-131d-w274, 2026-12-06. File reading only. No client was launched.
Scanner: the w245 scratch tools in `build/survey-131d-w245/` (`dump.py`, not committed) and `scripts/event_dat_blocks.py`. The reference recomp was read as evidence only.

### 0xA8: why no map opened

The w269 and w272 readings were correct. `0xA8` does not draw a map window. It edits a player mark slot.

- Operand layout: `a8 sub [map word] [slot word]`, 6 bytes. A word with bit 15 set is entry `n & 0x7fff` of the block reference table.
- Handler reading (reference `f_100b9780`, see `docs/chocobo-hot-and-cold-research-20261203.md`): it resets mark slot `slot` on map `map` and writes an empty name. Sub 0 opens and closes the map data around the change.
- The visible effect is only a mark that is gone from that map: the slot icon dims and the name is empty.
- A mark that was never placed has nothing to reset, so a bare `!cs` shows no change. The "no map line" of event 210 (La Theine) appears only when the map is not owned.
- No branch or condition guards the ops, no key item beyond map ownership is needed, and talk is not needed.

Decoded operands:

| Zone, event | Ops | Map | Slots reset | Source of the values |
| --- | --- | --- | --- | --- |
| 111, 516 (Ethereal Junction `0x106f1aa`) | 6 of 6, straight line, no IF | ref 25 = 111 | refs 3, 2, 7, 8, 9, 10 = slots 0, 1, 2, 3, 4, 5 | All literals from the block table. Bare `!cs 516` runs all six |
| 102, 7012 (Nickael `0x10662b8`) | op 9 of 12, after an IF on `0x1000` (menu choice) and a `0x1c`-style wait | ref 8 = 102 | slot word 0 = work local 0 | Local 0 is set by the earlier choice branch. Bare `!cs 7012` leaves it 0, so it resets slot 0 only |

### 0xA8 witness plan (ready to run)

The pair differs only if the earlier marks exist. Use map 111, slots 0 to 5 (event 516).

1. Both clients, fresh login: `!addallmaps`, `!zone 111`, wait 30 s.
2. Place marks in slots 0, 1 and 2 of the zone 111 map. Open the map, choose Markers, place, accept a name, for example "A", "B", "C". Reference: key-drive. Kuluu: agent `action` or keys. Close the map.
3. Capture the map marker list (slots 0 to 5) on both: frames and `state --path menu`. Expected: slots 0 to 2 named, 3 to 5 empty.
4. `!cs 516`. Wait for the event to end (about 2 s, no text).
5. Reopen the map and capture the list again.
   - Reference expectation: slots 0 to 2 dim (icon dimmed), names cleared (per `docs/sandoria-map-marker-interaction-observations.md` the client keeps a deleted name in the slot, so check whether `0xA8` clears it: that is the discriminating reading).
   - Kuluu expectation: Kuluu steps over the opcode, so the marks stay. Result `different`, `needs-fix`, owner `kuluu-next-f6s0.67.4`.
6. Control: repeat steps 4 and 5 without placing marks. Both clients should show no change (this is the w269 reading).
7. Cleanup: `!delmaps` is not needed. Delete any slot left over. Record the added maps on the Bead.
- Second witness (optional): zone 102, `!addallmaps`, place a mark in slot 0 of the zone 102 map, talk to Nickael (LSB `npcs/Nickael.lua`), take the branch that reaches op 9. Slot 0 is reset.
- If marks cannot be placed on Kuluu (the window shows no placement UI), record that as the first row of the Bead and score the placement UI separately.

### 0xA2: wait isolation

Event 55, zone 11, Twinkbrix `0x100b107` (ops listed with `dump.py 11 55 full`).

- Op 16 is `0x9f` with scheduler key "main", own actor `0x7ffffff8` twice, and ref 26. Op 17 is `0xa2` with the same actor pair and key "main". Nothing sits between them. Op 18 is the next `0x1d` text page.
- `0xA2` carries no duration operand. It blocks until the scheduler "main" started by the `0x9f` finishes. The wait equals the run time of the actor's "main" scheduler script (an animation or move list in the DAT), not a number in the event.
- Expected wait: the sum of the waits inside that scheduler script, measured in reference frames at 30 fps. Read it from the scheduler block of actor `0x100b107` in `ROM3/0/77.DAT` (ref 26 selects the entry). Until read, treat the wait as unknown but bounded: the w266 3 s sampling saw no difference, so it is shorter than 3 s or equal on both.

Measurement:

1. Launch both with `run-client.py --fps-cap 60` and a visible window, as in the `verify` skill burst section. Fresh login, `!zone 11`, `!gotoname Twinkbrix` (Kuluu: `!pos` next to the NPC), wait 30 s for the actor.
2. Start `scripts/capture_keydrive.py --burst` at 30 fps, 300 frames, on each client. Stamp each Enter press with `time.monotonic()` (reference key-drive, Kuluu agent `key`). Press through the dialogue to the choice that leads to op 16, then stamp the last press `T0`.
3. From the burst frames use `scripts/frame_scan.py` to find the first frame where the next text page box appears. `T1` is that frame's `client_elapsed_s` (Kuluu) or its burst stamp (reference). Wait = `T1 - T0`.
4. Cross-check on Kuluu with the agent socket `chat_line` event `t_mono` if the page text is logged. The reference has no `t_mono`, so use the frame stamps for it.
5. Also record the own actor's entity row at 100 ms steps between `T0` and `T1` (reference `--actor-flags` plus entity readback; Kuluu `state --scene`). The wait should hold until the actor's motion ends in both.
6. Repeat 3 times per client. A divergence needs a mean gap over 0.3 s (9 frames at 30 fps) and a spread under 0.1 s.
- Alternate bare-`!cs` witness (no menu choice): zone 144 event 32000 (master block). Use `!cs 32000` and measure from the command stamp to the first text page.

## Synthetic or param-gated witnesses (w280)

Author: survey-131d-w280, 2026-12-06. File research only. No client, server or lease was used.
Question: can the synthetic provider or a local-server Lua overlay make both clients run an event that executes `0x91`, `0x60` subs 0 and 1, `0xAE` sub 2, `0xA8` sub 1 or `0x74`? Also `0x60` sub 2, `0xAE` sub 0 and `0xA8` sub 0.

### What a server can and cannot supply

- The event VM runs script bytes from the zone event DAT. The server sends only an event number and parameters: s2c `0x032` (event number, `EventPara`, mode) and `0x034` (the same plus eight parameter words).
- The provider kinds `event-overlay`, `packet-injection` and `packet-rewrite` (`scripts/synthetic-provider/registry.json`) start an original event id with chosen parameters. None of them carries script bytes.
- Both clients look the event up in the DAT block table by id. An id with no block starts nothing.
- Route (a), a server-supplied script, does not exist for either client.

### Route (b): param-gated branches

The scanner walked each event entry, but it missed three kinds of branch. This check adds them.

- `0x82` range-rect miss: the jump target is the u16 at +5. A hit or a miss depends on the player position, so `!pos` can choose the arm.
- `0x9D` sub 7 indexed call: the table is at +2 and the index is a work operand. A parameter can select the entry.
- Both arms of every `0x01 0x02 0x1A 0x3E 0x44` jump were already followed.
- Method: the w245 `scan.py` walk plus these targets. The `0x9D` sub 7 table was read for 0 and for 12 entries. Scratch `build/survey-131d-w245/` (not committed).
- Result: the extension adds no use of any gap opcode in either run. It found no use of `0x91`, `0x74`, `0x60` subs 0 and 1, `0xAE` sub 2 or `0xA8` sub 1. The shipped events hold 8 `0x82` uses and 16 `0x9D` sub 7 uses, so the extension did walk new arms.
- The only `0x91` hits come from three event entries that stop on an unknown opcode (zone 37 event 1032, zone 70 events 488 and 497). The byte `0x91` sits in a table of 16-bit pointers there, with sub bytes 128 and 28. It is data decoded as code, not a use.
- Thirteen non-zone DATs parse as event tables. They hold none of these opcodes.
- 261 entries do not decode (235 run past the data end, 26 hit an unknown opcode). Their decoded part holds none of these opcodes either, apart from the three false hits above.
- So no `!cs id p0 p1 ...` value and no `0x034` parameter byte reaches these opcodes. A parameter changes which existing branch runs. It cannot add an opcode.

### Per branch

| Branch | Route | Setup |
| --- | --- | --- |
| `0x91` speed base | Not reachable without asset edits | No event in `30261102_0` reaches it. The server cannot add one. |
| `0x60` sub 0 | Not reachable without asset edits | Same. Only sub 2 appears in shipped events. |
| `0x60` sub 1 | Not reachable without asset edits | Same. |
| `0x60` sub 2 | Real event, no synthetic needed | Zone 51 event 518 (lead `0x10332de`, op 14 of 145). Alternate zone 280 event 1087. See witness 12 above. |
| `0xAE` sub 0 weather | Real event, no synthetic needed | Zone 17 event 32001 (master), bare `!cs 32001`, op 476 of 516. Faster: zone 210 event 191, op 3 of 83, weather 1. See witness 2. Unpaired only because nobody has run the pair. |
| `0xAE` sub 2 name colour reset | Not reachable without asset edits | No use. Sub 1 (zone 237 event 923) sets the colour but never resets it. |
| `0xA8` sub 1 reset without opening | Not reachable without asset edits | No use. Sub 0 resets a mark (zone 111 event 516, bare `!cs 516`; marks first, see w274). |
| `0x74` render set | Not reachable without asset edits | No use. |

### Route (c): a patched event DAT outside Git

- Both launchers accept an install path: `run-client.py --game` and `run-reference.py --game` (the reference check requires matching DLLs, not matching event DATs).
- A scratch copy of `build/game-installs/30261102_0` with one patched zone event block would make both clients run the same synthetic bytes. The patch could be one event in a zone with a simple entry.
- This is an asset edit. No patched file or byte dump may enter Git. It runs the handler only, with bytes no game ever ran. It cannot show what the shipped game does.
- Whether the reference accepts a patched DAT (file hash checks, DAT cache) is not tested. Do not start it without the user decision on excluding these opcodes.
- Recommended: leave the five branches open as "no shipped use". Score them by handler reading, or exclude them from the census, as the "No reachable witness" section above says.

### Census blockers

`blocker_note` is set on the gaps that name these opcodes: npc (render flags with `0x74`), npc (motion setters with `0x91` and `0xAE` sub 2), world-render (`0x60` subs 0 and 1), map (`0xA8` sub 1).
