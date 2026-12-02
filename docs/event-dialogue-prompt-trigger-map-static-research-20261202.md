# Event dialogue prompt trigger map (static research, 2026-12-02)

Survey worker: survey-485f-h91. Bead: `kuluu-next-f6s0.18.54`. No client was launched.
The run stopped early. Variants marked "not yet mapped" need a later pass.

## Identity

- Reference pin: `reference/xi-on-anything` 4cb22de. Game build `30261102_0`, install `build/game-installs/30261102_0`.
- Text rules come from `docs/event-prompt-codes-research-20261202.md` (same pin and build). This map adds triggers only.
- Message text was read from the zone dialog DATs with a scratch parser (XOR 0x80 container, as in `ffxi-dat/src/dmsg.rs`). The scanner is not in Git.
- Zone dialog file id: zone + 6420 (zone < 256). Event DAT id: zone + 5820. Paths are under `ROM/`.
- Event ids and actors come from the earlier byte scan in the research doc. They are locators, not decoded scenes. A trial must confirm each launch.
- LSB scripts (checkout `/private/tmp/lsb-upstream-20261130`, ab44f8e0) are staging help only, not client authority.
- Route for zone-block events: `!zone N`, then `!exec player:startEvent(E)` on the leased character.

## Observables to record in both clients

1. Prompt arrow (panel glyph and chat log marker) on the first and later segments.
2. Time from line start to next line, in ms, with no input. Compare with NN x 1000 ms (7F 34/35/36) or raw ticks x 16.7 ms (7F 38).
3. Whether Enter during the timer changes anything.
4. Chat log lines per segment (mode and count). Reference saw whole text as one log line at start (mode 150) and later segments as mode 152 (`docs/event-prompt-codes-paired-observations-20261202.json`).

## Variant map

| Variant | Trigger (primary) | DAT and message id | Alternate | Status |
| --- | --- | --- | --- | --- |
| 7F 34 NN ends entry (timed prompt) | Zone 234 Bastok Mines, event 1, director actor 17735681. `!zone 234`, `!exec player:startEvent(1)`. Needs a character with the zone-234 visited bit unset for the Kuluu run. | Dialog `ROM/25/43.DAT` (id 6654), msgs 10480 to 10488. 10480 ends `7F 34 05`, 10481 ends `7F 34 07`, 10488 ends `7F 34 05`. | Zone 230 event 75, msgs 9090 and 9092 of `ROM/25/39.DAT`: `7F 34 01` then bare `7F 31`. Not launched. | Reference already observed. Kuluu side open. |
| 7F 34 00 | Zone 234 conquest guard Crying Wind, I.M. (actor 17735687). Msg 11251 of `ROM/25/43.DAT` reads `7F 34 00 7F 31`. LSB route not found. Event id (scan 32761) is unconfirmed. | `ROM/25/43.DAT`, msg 11251 | Zone 230 event 639 is a Diary NPC in LSB (`zones/Southern_San_dOria/npcs/Diary.lua`). Its messages were not checked for 7F 34 00. | Candidate only. Trigger not yet mapped. |
| 7F 38 NN MM | Zone 231 Northern San d'Oria, event 30035, actor 17723826 Unity_Master. | `ROM/25/40.DAT` (id 6651), msg 18743 `7F 38 C8 00` = 200 ticks (3.33 s). | The same line exists in zones 230, 232 and 234 to 241 (research doc). | LSB uses 30035 for an RoV mission (`missions/rov/1_01_Rhapsodies_of_Vanadiel.lua`), not for Unity. Launch must be confirmed. Not yet mapped. |
| Prompt-less line | Zone 235 Bastok Markets, event 8700, Home Point #1 (actor 17739860). Already run live on the reference (`docs/event-homepoint-live-observations.json`). | `ROM/25/44.DAT` (id 6655), msgs 6501, 6504, 6507: no 7F code. | none | Reachable. No frame timing yet. |
| Chat-log segments | Zone 234 event 6013 (Bountibox), msg 16145 of `ROM/25/43.DAT`: part A, `7F 36 02`, part B, `7F 31`. | `ROM/25/43.DAT`, msg 16145 | Zone 87 event 34, msg 12728 of `ROM/24/24.DAT` (`7F 36 01`). Zone 234 event 120, msg 14218 (`7F 36 02`). | Reference observed (paired doc). Kuluu log side open. |

## Extra timed prompts that need no new trial family

- 7F 35 NN then bare 7F 31: zone 234 event 6002, msg 16122 (`7F 35 01`). Zone 184 event 28, msgs 7662 to 7666 of `ROM/24/121.DAT` (`7F 35 04`).
- Both were paired once. Bead `kuluu-next-f6s0.18.54` rows record the result.

## Per-variant expected record (static rule, to be checked)

- 7F 34: no input needed. Waits NN s. Enter does not skip. No panel arrow expected. Reference narration showed NN s plus about 0.75 s per line.
- 7F 34 00: ends after about one window update. The bare `7F 31` after it adds no wait.
- 7F 38 C8 00: waits 200 sixtieths. Enter does not skip.
- Prompt-less: ends after one window update. Text stays in the chat log.
- Chat log: first segment is logged at once. Each later segment is logged when appended.

## Unreachable or not yet mapped

- 7F 34 00: no LSB route found in this run. Alternative: synthetic provider (`scripts/synthetic-provider/`, `docs/provider-gap-staging-recipes-20261202.md`) with msg 11251 text, if no live trigger is found.
- 7F 38: launch of event 30035 is unconfirmed. Search the Unity_Master NPC scripts in LSB first.
- Searched: `ROM/25/39`, `40`, `43`, `44`, `ROM/24/24`, `ROM/24/121` by message id. LSB `startEvent` calls for 75, 639, 8700, 28, 1, 120, 6002, 6013, 30035 (only 639 and 30035 matched; the rest are zone-block or NPC-block events outside the LSB zone scripts searched).
