# Event transport status (0x4F), the 0xAB gate, and camera attach mode 15: static research

Worker: survey-rs1, 2026-12-02. Mode: static research. No client was launched. No lease beyond the session lease. No server state was changed.
Beads: kuluu-next-dwfc.8.5.1 (event door 0x4F values and the 0xAB gate) and kuluu-next-dwfc.5.1.2 (camera attach mode 15).

## Provenance

- Reference: pin 4cb22de1, recomp `build/reference-november/generated` (game 30261102_0). Read as evidence only.
- Game data: `build/game-installs/30261102_0`. Event DAT scan `artifacts/scene3/door.json` (survey-scene3, untracked, 294583 reachable hits over all zone event DATs). Chunk walker `artifacts/survey-485f/h80/h80lib.py` (untracked).
- Server hints (not authority): xi-trial LandSandBoat `/server/data/zones/*/zone.yaml` `transport:` blocks, `/server/scripts/zones/{Port_Bastok,Port_Jeuno}/Zone.lua`, `/server/scripts/enum/key_item.codegen.lua`.

## Opcode 0x4F writes transport status, not door status

- Handler 0x100b69b0. It reads one operand (immediate or work value), adds 0x12, and writes the sum to the event thread's own actor at entity +0x174 (StatusEvent). It skips the write while that actor has +0x120 bit 0x4. Width 3.
- All 20 reachable 0x4F hits in installed zone event DATs sit in the block of a transport actor (airship, ferry, barge or Manaclipper). None sits in a door block.
- In each board event, 0x12 plus the operand equals the departing animation that LSB sends for that berth on the wire. The table lists the event, actor, written value and LSB departing animation.

| Zone | Event | Actor | Value | LSB run, departing animation |
|---|---|---|---|---|
| 2 Carpenters' Landing | 14, 40, 16 | 16785748 | 19, 21, 25 | barge runs 19, 21, 25 |
| 4 Bibiki Bay | 14, 16 | 16793984 | 19, 21 | Manaclipper 19, 21 |
| 50 Aht Urhgan Whitegate | 200, 203 | 16982046 | 19, 21 | Mhaura boat 19, Nashmau boat 21 |
| 53 Nashmau | 200 | 16994327 | 23 | Whitegate boat 23 |
| 54 Arrapago Reef | 65535 | 16998994 | 19 then 18 | cutter holding 18 (trigger unknown) |
| 232 Port San d'Oria | 700 | 17727598 | 19 | San d'Oria-Jeuno airship |
| 236 Port Bastok | 71 | 17743971 | 19 | Bastok-Jeuno airship 19 |
| 240 Port Windurst | 10002 | 17760420 | 19 | Windurst-Jeuno airship |
| 246 Port Jeuno | 10010, 10011, 10012, 10013 | 17784936 | 19, 23, 21, 25 | San d'Oria 19, Windurst 23, Bastok 21, Kazham 25 |
| 248 Selbina, 249 Mhaura | 200 | 17793088, 17797182 | 19 | ferry 19 |
| 250 Kazham | 10000 | 17801320 | 19 | Kazham-Jeuno airship |

- LSB starts these events from `onTransportEvent` when the ship departs and the player stands in the run's boarding cuboid with the pass key item. A `!cs` start does not spawn the ship. This explains the survey-scene3 result for event 71.
- Effective status (0x1008eb72): the actor uses +0x174 instead of the wire status +0x16c only while actor +0x120 bit 0x80 and event flag 0x104819a5 are set. Event start code at 0x100bd1a0 sets bit 0x80 on actors in the event actor list (probable reading). The trial must show whether the ship is in that list.
- Kuluu: `ffxi-event` decodes 0x4F to a Mount cue with status 18 + operand. `trigger_event_doors` drops every value other than 8 and 9. `TransportPlugin` (`kuluu-render/src/transport.rs`) poses the ship from the wire animation only.
- Prediction: the event value equals the wire value at departure, so both clients should show the same departure. A difference can appear only when the event start arrives before the departing 0x00E. If the trial shows one, the reason class is `needs-fix` against the transport plugin.

## The +0x120 bit 0x4 gate is not reachable in shipped data

- Only 0xAB sub 3 (0x100bad2a) sets bit 0x4, and only 0xAB sub 4 (0x100bad5b) clears it. Both act on the thread's own actor. Jump table 0x100bb108 confirms the sub mapping. No other code path in the recomp sets that bit.
- 0x4C, 0x4D and 0x4F also write the thread's own actor. The gate can only change a write when one actor's block uses both 0xAB sub 3 and a status write.
- In the install, 296 actors use 0xAB sub 3 or 4, and 0x4C, 0x4D or 0x4F appear in other blocks. No actor appears in both sets. Events that mix 0xAB with door writes use subs 5, 6, 9, 10, 15 and 16 only.
- Result: the gate never changes a shipped door or ship status. Kuluu's missing gate has no observable effect on shipped data. Census disposition: excluded.

## Camera attach mode 15 is not reachable in shipped data

- The install has one mode-15 camera route: chunk `rtes` (kind 0x06, 96 bytes) in ROM/231/62.DAT, file id 57182.
- A raw byte search of the whole install finds the name `rtes` only in that file: the camera chunk, scheduler `rtes`, and that scheduler's stage that plays the camera. Other files contain the bytes only inside text or compressed data.
- No other scheduler in the file names scheduler `rtes`. No event DAT contains the bytes. FFXiMain.dll has no `rtes` or `setr` literal.
- Event 0x45 names its routine by four inline bytes and its file by an operand value. For these cutscene files, the file id is 56641 plus that value (an inferred mapping). It matches files 57175, 57183 and 57184 for values 534, 542 and 543. Value 541 is file 57182. Only zone 89 event 28 uses offset 541. It names 38 of the file's 40 schedulers. Schedulers `r105` and `rtes` are never named. Camera `r005` has no scheduler.
- All 160470 0x45 hits use a constant file operand, never a work value. So no server parameter can choose this file and routine.
- Result: no shipped event, scheduler or client code reaches mode 15. A retail server cannot reach it either, so `retail-only` does not apply. Census disposition: excluded.
- Kuluu effect: none in shipped content. The mode 15 decode remains in the kuluu-next-dwfc.5.1 unit-test acceptance.
