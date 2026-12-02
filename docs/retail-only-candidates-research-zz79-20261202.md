# Retail-only candidates: input identification (zz79, 2026-12-02)

A desk audit (zz78) proposed census gaps 347, 368, 370 and 516 as `retail-only`.
Its only reason was "inputs not identified".
This note identifies those inputs from game data and gives one verdict per gap.
It changes no census, scorecard or Beads state.

## Provenance

- Host: Mac (desk work, no client launch, no lease).
- Game install: `build/game-installs/30261102_0`, FFXiMain sha256 `d809ebe3...`.
- Reference pin: `reference/xi-on-anything` at `4cb22de`. Recomp addresses below are provenance only. No recomp code was copied.
- LSB image: `ghcr.io/landsandboat/server@sha256:3177d4f6...` (LSB 73e01519). It was inspected read-only with `--network none`.
- Tool: a throwaway probe on `ffxi-dat` and `ffxi-event` in `artifacts/survey-e1c4-zz79/probe/` (not in Git).
- Dialog dumps: `artifacts/survey-e1c4-zz79/dlg/` (not in Git).
- String ids below are dialog-table indices. Dialog DATs are XOR 0x80.

## Shared finding: the 0x00A text-table selector

The zone dialog and event DATs do not always follow the zone id.
The 0x00A handler (call at `0x100967dd`) passes four packet fields to zone init `f_100aed00`:
EventNum `[0x62]`, EventPara `[0x64]`, EventNo `[0x40]`, and ZoneSubNo `[0x9e]`.
The copies are written at `0x100fb07e`-`0x100fb0b8`.

Zone init picks an event area number n:

| Condition | n |
|---|---|
| 1000 <= ZoneSubNo <= 1299 | ZoneSubNo + 1000 |
| EventNum == EventNo | EventNum |
| otherwise | EventNo + 1000 |

Event DAT loader `f_100aeb80` maps n to a file id:

| n | Event fid |
|---|---|
| < 256 | n + 5820 |
| 256-999 | n + 84735 |
| 1000-1999 | n + 56881 |
| >= 2000 | n + 65611 |

Dialog loader `f_100ae1e0` uses language table `0x1038b610` (lookup `0x1025cb90`):

| n | Dialog fid |
|---|---|
| < 256 | n + 6420 (key 0x6b) |
| 256-999 | n - 256 + 85591 (key 0x6e) |
| 1000-1999 | n - 1000 + 57945 (key 0x6c) |
| >= 2000 | n - 2000 + 68511 (key 0x6d) |

LSB sends ZoneSubNo from `instance_list.overlay_id` (`0x00a_login.cpp:158`).
Every row in the image has `overlay_id` NULL, so LSB never selects an overlay table.

## Odyssey tables (gaps 368 and 370)

ZoneSubNo 1019-1026 gives n 2019-2026 and these tables:

| ZoneSubNo | Dialog fid | Path | Event fid | Content |
|---|---|---|---|---|
| 1019, 1020 | 68530, 68531 | ROM/363/103-104 | 67630, 67631 | Sheol A (Perdition A-1..A-7) |
| 1021, 1022 | 68532, 68533 | ROM/363/105-106 | 67632, 67633 | Sheol B |
| 1023, 1024 | 68534, 68535 | ROM/363/107-108 | 67634, 67635 | Sheol C |
| 1025, 1026 | 68536, 68537 | ROM/364/114-115 | 67636, 67637 | Gaol (NM menu, RP, Porter Moogle) |

- Entries 0-7231 of every table equal Walk of Echoes [P1] 298 (fid 85633) and [P2] 279 (fid 85614).
  Both base tables hold 7044 "Jump into the vortex?".
  So Sheol and Gaol are overlays on zones 298 and 279. Which zone pairs with each odd or even id is not verified.
- Event DAT 67630 (ROM/363/61) actor ids are `0x1000000 + 1019*4096 + index`. For example, 20951602 has events 1020-1022.
- Event DAT 67636 (ROM/364/108) actor 20975716 event 1001 is the Gaol NM menu (refs 7254, 7255).

Identified lines:

- 68530-68535 id 7249: "You receive {Num:0} moogle segment{Plural:0}[/s] for a total of {Num:1}."
- 68536-68537 id 7252: the same segment line.
- 68536 id 7253: "You receive {Num:0} RP from {Choice:2}[Dealan-dhe/.../Bumba] for a total of {Num:1}."
- 68536 id 7259: "{Choice:1}[You will be able to receive more RP if you use/You now receive more RP because you used] {ItemArticle:0} {Item:0}."
- Item 6608 "Moogle Amp.": "Increases certain rewards earned within Odyssey."

No event block in 67630-67637 references 7249, 7252 or 7259.
These lines are server zone messages (0x02A or 0x036), resolved against the current table.
No text names "consecutive", "three" or an enhanced amplifier. Item names hold no other Odyssey amplifier.

## Verdicts

### 347 Crafting Escutcheon order, reminder, on-site synthesis: synthetic-feasible

- Zone 230 Southern San d'Oria. NPC Faulpie 17719379. Event DAT fid 6050 (ROM/21/39). Dialog fid 6650 (ROM/25/39).
- Lines: 16583 request ordinal, 16584-16587 customer and location, 16588-16589 "near the customer" reminder, 16590-16600 report and abandon.
- Other guild masters carry the same lines: ROM/25/40, 43, 44, 46 and 50.
- Spec: overlay (or `!cs`) on Faulpie event 3581: `!cs 3581 851 1 1 0 0 0 0 1`.
  Events 3576 and 3582 hold the neighbouring branches. Bundle `kuluu-next-9mxi`.
- That replay already exists in `docs/escutcheon-proximity-observations-20261122.json`. Its reminder row is matched.
- Unknown params: the request index and customer selector change the visible customer, zone and item.
  The other branch values are not yet enumerated.
- On-site synthesis uses only the generic synthesis packets. No customer or proximity text exists outside ROM/25.
  The proximity check is server-side and has no client output of its own.

### 516 Adoulin NM reward box: synthetic-feasible (opening); retail-only (eligibility, reward and despawn values)

- "Treasure Box" actors and events:

| Zone | Actor | Event | Event DAT |
|---|---|---|---|
| 260 Yahse | 17842679 | 5005 | ROM9/5/57 (fid 84995) |
| 261 Ceizak | 17846757 | 5005 | ROM9/5/58 |
| 262 Hennetiel | 17850874, 17850875 | 5005, 5006 | ROM9/5/59 |
| 263 Yorcia | 17854939 | 5004 | ROM9/5/60 |
| 265 Morimar | 17863372 | 5006 | ROM9/5/62 |
| 266 Marjami | 17867135 | 5005 | ROM9/5/63 |
| 267 Kamihr | 17871174 | 5005 | ROM9/5/64 |

- Each box event is 25 bytes: the "open" schedulor motion on the target, a wait, an unlock, then end.
  It shows no text and reads no params, so params cannot change visible output.
- Item 1065 "Orvail Box Key" exists. No dialog line names the key, box or expiry.
- Spec, bundle `kuluu-next-9mxi`:
  1. `!additem 1065`.
  2. `!exec` to place and show the box actor.
  3. An overlay `onTrade`/`onTrigger` that starts the zone's box event.
  4. Generic treasure-pool or obtain packets for the reward.
- Retail-only remainder: the box model id, the reward contents and message, and the despawn timing.
  LSB places these boxes at the origin with model 2348 or 50, and no script.
  Capture: one retail NM kill, key trade, open and timeout, recording 0x00E, 0x0D2/0x0D3 and 0x02A.

### 368 Vortex extra Mog Segment award: synthetic-feasible (text); retail-only (trigger and amount)

- Text: Sheol table id 7249 (Gaol 7252). Num0 is the award and Num1 is the total. Both change visible output.
- Spec, bundle `kuluu-next-4y3c`:
  1. Mark zone 298 or 279 as `type: [instanced]` in the provider's `data/zones/walk_of_echoes_p1|p2/zone.yaml`. The image lacks it.
  2. Add an `instance_list` row with `overlay_id` 1019 (Sheol A) and an instance script.
  3. Run `!instance <id>`.
  4. Run `!exec player:messageSpecial(7249, award, total)`.
  Fall back to `!inject` 0x02A (bundle `kuluu-next-ak76`).
- Unverified: whether LSB loads instances there, and whether 0x02A resolves against the n table.
- Retail-only remainder: whether the extra award is a second 7249 line or a larger Num0, its order relative to battle message 824, and its values.
  Capture: one retail Sheol run ending at the Otherworldly Vortex, with the 0x02A/0x029 order and the 0x118 balance.

### 370 Enhanced amplifier qualification: synthetic-feasible (text); retail-only (qualification rule)

- Text: Gaol table 68536 id 7259. Choice1 picks "will be able" or "now receive". Item0 is 6608 or the unknown enhanced item.
- Spec: the same instance route with `overlay_id` 1025. Then `!exec player:messageSpecial(7259, 6608, choice)`. Bundle `kuluu-next-4y3c`.
- Retail-only remainder: the "three consecutive battles" counter, and which item id the next amplifier is.
  No data source shows a counter or a second amplifier item.
  Capture: three consecutive retail Gaol RP battles, recording every 0x02A after each battle.
