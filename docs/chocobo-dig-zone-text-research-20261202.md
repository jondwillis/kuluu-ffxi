# Chocobo Hot and Cold and dig zone text

## Sources

- Bead `kuluu-next-f6s0.27.4`. Census gap "Chocobo Hot and Cold: field marker, distance-based dig feedback and hunt ending". Actor `survey-f8a8-w23`, 2026-12-02. Static reading only. No client, build, lease or server lock.
- Game `30261102_0` (installed `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`). Reference pin `4cb22de1`.
- Dialog DATs: file id = 6420 + zone, resolved with `FTABLE.DAT` and `VTABLE.DAT` from `build/game-installs/30261102_0`. Layout: u32 magic, offset table XOR `0x80808080`, text XOR `0x80` (as parsed by `ffxi-dat/src/dmsg.rs`). A scratch Python reader decoded them. Entry index equals the message id.
- Server ids: read from the deployed trial image (`xi-survey-map-1`, `/server/scripts/zones/*/IDs.lua`, read-only). They are fixture leads, not behaviour authority.

## Hot and Cold lines (zone 104, Jugner Forest)

DAT file id 6524, `ROM/24/41.DAT`, SHA-256 `d2027ef2b84c63e3ac2cababd2eb7a259535acc53e993de3a7a34d8beb57611d`. Every entry ends with prompt code `7F 31 00` and a newline. A `(...)` part is a second line after a newline control byte.

| Id | Text | Role |
| --- | --- | --- |
| 8646 | There is treasure somewhere in the vicinity of this marker... | Map marker shown (event 901) |
| 8647 | K-KWEHHH!!! (You're right on top of it!) | Nearest tier |
| 8648 | Kwehhh!? (The treasure is close!) | Near tier |
| 8649 | Kweh!? | Middle tier |
| 8650 | Kweh. | Far tier |
| 8651 | ... | Farthest tier |
| 8652 | Kweh! Kweh! Kwehhh! (You've found a treasure chest!) | Chest found |
| 8653 | You cannot open that treasure chest. | Chest refused |
| 8654 | Your chocobo seems a little fatigued. | Fatigue warning |
| 8655 | Your chocobo refuses to dig any more. Perhaps you should try another day. | Exhausted, hunt ends |
| 8656 | You cannot retrieve the treasure chest just yet. Try again in a few moments. | Chest cooldown |
| 8657 | KWEHHHHHH!!! (You've hit the jackpot!) | Jackpot |
| 8658 | Your chocobo seems especially sharp today! | Bonus (not Hot and Cold proven) |
| 8659 | Your chocobo seems especially energetic today! | Bonus (not Hot and Cold proven) |
| 8660 | Which item will you obtain? ... (menu of items) | Reward choice menu |

The roles are inferred from the wording and order. Which tier maps to which distance, and the chat log mode, are not observed.

## Same block in the other zones

Search keys: "vicinity of this marker" and "right on top". Eight zones carry the block. The id of the marker line is shown. The next ids follow the same order (marker +1 right on top, +2 close, +3 Kweh!?, +4 Kweh., +5 "...", +6 chest found, +7 cannot open, +8 fatigued, +9 refuses, +10 cannot retrieve, +11 jackpot).

| Zone | Name | Dialog DAT | Marker id | "You dig and you dig" | Server FIND_NOTHING |
| --- | --- | --- | --- | --- | --- |
| 102 | La Theine Plateau | ROM/24/39.DAT | 7906 | 7251 | 7251 |
| 103 | Valkurm Dunes | ROM/24/40.DAT | 8081 | 7269 | 7269 |
| 104 | Jugner Forest | ROM/24/41.DAT | 8646 | 7743 | 7743 |
| 108 | Konschtat Highlands | ROM/24/45.DAT | 7568 | 7251 | 7251 |
| 109 | Pashhow Marshlands | ROM/24/46.DAT | 8635 | 7269 | 7269 |
| 117 | Tahrongi Canyon | ROM/24/54.DAT | 7742 | 7269 | 7269 |
| 118 | Buburimu Peninsula | ROM/24/55.DAT | 8107 | 7288 | 7288 |
| 119 | Meriphataud Mountains | ROM/24/56.DAT | 8515 | 7269 | not checked |

The relative pattern holds in every zone listed. Zones 100, 101, 105 to 107, 110, 111, 115, 116, 120 and 126 to 127 hold the ordinary dig line but no Hot and Cold block. Zones 114 and 121 to 125 have no dialog DAT in this install, so the earlier static claim of Hot and Cold text there is not confirmed.

DAT SHA-256 per zone (104 is above):

- 102: `b1dcf2233a36676f48c8ab718ef6476568db1ffd9bf8dded6393133d513aa65b`
- 103: `37e7fd01b78fb63ed0ec37ebe3eeebdf74217f233215a503512234f9577ae953`
- 108: `5f3f26db8945a4fd0dc2fb88c85c132a0624896315db46d7e517d765bbd4f1bc`
- 109: `65d9bdb53d0e96540369c95ce061aa6a41842e01cad9d3eeebc4cb1683dffc21`
- 117: `ec98f1194bd587056545681726566b573a23cc1bb794c254143e3d6cdde6d4dd`
- 118: `61c905fc67414b70ab5f34179fc63b6f837ce3a672c0412faed864fe97817e1c`
- 119: `9e51e3c135aa7a157dc187e8dc7d2cd294be194a08145d3a366612b6b7a59180`

## Ordinary dig lines (same zones)

The deployed server numbering matches the DAT numbering in every zone compared (Jugner Forest, Valkurm Dunes, Konschtat Highlands, La Theine Plateau, Tahrongi Canyon, Buburimu Peninsula, Pashhow Marshlands).

| Message | Jugner Forest id | Text |
| --- | --- | --- |
| ITEM_OBTAINED | 6417 | Obtained: {item}. |
| DIG_THROW_AWAY | 7741 | You dig up {item}, but your inventory is full. You regretfully throw the {item} away. |
| FIND_NOTHING | 7743 | You dig and you dig, but find nothing. |
| FOUND_ITEM_WITH_EASE | 7818 (server) | It appears your chocobo found this item with ease. |

LSB sends these from `scripts/globals/hobbies/chocobo_digging/logic.lua` (`player:messageSpecial` and `messageText`). This is ordinary gysahl digging, not Hot and Cold. The same fixture steps also cover the census rows "Chocobo digging: item found" and "nothing found line".

## Server side

- The deployed image has no Hot and Cold logic. A search of `/server/scripts`, `src` and `modules` for Tandjana and hot-and-cold finds nothing.
- `Bastok_Mines/npcs/Keturah.lua` only starts event 546 with `(VanadielTime(), 0, 5)`.
- `xi.chocoboGame` in `globals/chocobo_riding_game.lua` is the Chocobo Riding Game (Zone.lua `afterZoneIn` shows TIME_ELAPSED 8500). It is not Hot and Cold.
- No script sends messages 8646 to 8657. Only packet injection can show them.

## Marker (prior static finding, not rechecked here)

`survey-e1c4-xe` (comment on the Bead): the marker is event 901 on global actor `0x7FFFFFF0`, with event opcodes `0x89` (map open) and `0x8B` (map marker). Kuluu `ffxi-event` already emits MapOpen and MapMarker cues. A lock-server worker cannot start that event without a private handler. Treat the marker as unproducible until one exists.

## Fixtures

`scripts/synthetic-provider/registry.json` now has `zone-msg-hotcold-104-8646` to `zone-msg-hotcold-104-8657`. Each is an s2c `0x02A` text line (MesNum `0x8000 + id`, zero parameters) with lock bundle `kuluu-next-9mxi`. Test: `test_hot_and_cold_zone_text` in `scripts/test_synthetic_provider.py`.

## Steps for a lock-server worker

1. Lease the server lock, a reference and a Kuluu account. Verify baseline settings.
2. `!zone 104` (Jugner Forest) on both clients.
3. Run `!inject synthetic/zone-msg-hotcold-104-<id>.bin` for each id 8646 to 8657 on both clients, in order.
4. Capture chat log text, log mode (colour), and the continue-prompt behaviour for each line. Expected text is in the table above.
5. For the ordinary dig rows: mount a chocobo in Jugner Forest, `!additem` a gysahl green, dig. Expect 6417 on success, 7743 on nothing, 7741 on a full bag.
6. Repeat one id in a second zone (for example 103 marker 8081) to confirm the per-zone offsets.

## Unresolved

- Distance tier to line mapping (needs retail packets or a private provider).
- Log mode and window of lines 8647 to 8657.
- Marker event 901 start, `0x8B` operand layout, hunt cancel on zone change or disconnect.
- Zone 119 server id and zones 114, 121 to 125 (no DAT).
