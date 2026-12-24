# What ends the zone-arrival download bar (kuluu-next-01za0, 2026-12-24)

This record answers one question left open by `docs/zone-download-bar-same-zone-observations-20261224.md` (the w142 record).
No Kuluu client ran and no Kuluu source changed.

## Answer

The reference bar waits for the reply to its own conquest request, not for actors and not for a timer.
On each zone arrival the client sends c2s 0x05A. The bar text goes away when s2c 0x05E (conquest) arrives.

## Identities and method

- Reference: pin 4cb22de1, game 30261102_0, baseline, `--timing`, account `sv8ref1128` (Lobbyrone), shared xi-trial, laptop.
- Static reading of the pinned recomp gave the candidate waits. One launch then timed them.
- `artifacts/implement-084c-w148/bartap.py` logs three things on one clock, read-only: every packet id in and out,
  the client's wait state for the bar, and frames (0.5 s apart to 32 s). Logs and frames: `artifacts/implement-084c-w148/<case>/`.
- Times are seconds after the command. "Text off" is the frame on which the wait state cleared.

## What the bar shows (static reading, confirmed by the trace)

The top help bar has three independent parts. Each has its own wait:

| Part | Shown while |
| --- | --- |
| Right icon (bag) | the all-loaded inventory packet (s2c 0x01D, state 1) has not arrived |
| Left icon | the first containers have not arrived; the first item of a later container ends it. It ends with the bag icon, or one datagram (0.4 s) before |
| Centred "Downloading data ..." | a request that the client marked as pending has no reply |

The centred text is a general marker: several menus also raise it for their own requests.
On zone arrival, the only pending request is the conquest one. The bar stays while the text is up.
After the text ends, the empty bar stays for a moment, then the compass returns.
Static reading found no time limit on the conquest wait and no actor count in it.

## Trace

| Case | Command (from) | 0x05A out | 0x01D all-loaded | 0x05E in | Text off | Last frame with bar | 0x00E before / after 0x05E |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a | `!pos 147 -49.7 116 100` (248) | 6.40 | 11.41 | 11.819 | 11.821 | 12.1 | 0 / 0 |
| b | same (100) | 5.98 | 11.07 | 11.950 | 11.953 | 12.2 | 0 / 0 |
| c | `!homepoint` (100 to 230) | 6.66 | 11.68 | 12.497 | 12.503 | 12.6 | 28 / 0 |
| d | `!homepoint` (230 to 230) | 6.00 | 11.19 | 12.452 | 12.456 | 12.7 | 28 / 0 |
| e | `!pos 147 -49.7 116 100` (230) | 6.31 | 12.42 | 12.930 | 12.933 | not read (bright sky) | 0 / 0 |
| f | same (100) | 6.10 | 12.03 | 13.119 | 13.121 | not read (bright sky) | 0 / 0 |
| g | `!homepoint` (100 to 230) | 6.32 | 11.95 | 12.811 | 12.816 | 13.2 | 28 / 0 |

- In 7 of 7 arrivals the text ended 2 to 6 ms after 0x05E. It never ended on 0x01D: that came 0.4 to 1.3 s earlier.
- Cases a, b, e, and f received no 0x00E at all, and the bar still ended. An actor rule cannot explain them.
- In zone 230 the 28 NPC packets arrived in the same two datagrams that end with 0x05E.
  This is why Kuluu's actor rule agrees with the reference there.

## Why the time varies

The server queues its answer to the zone-in requests and sends it in order. 0x05E is near the end of that queue.
Here 234 to 288 packets in 11 to 15 datagrams, about 0.4 s apart, came between 0x05A and 0x05E: 5.4 to 7.0 s.
A slower or repeated datagram moves the end. Case f received one datagram twice, 0.5 s apart.

## The six w142 cases

| w142 case | Reference bar end | Repeat here | Result |
| --- | --- | --- | --- |
| from another zone into 100 | 12.2 | 12.1 (a) | predicted within 2 s |
| `!pos ... 100` in 100 | 12.2 | 12.2 (b), text off 13.1 (f) | predicted within 2 s |
| `!pos` with no zone id | none | not repeated | predicted: no zone arrival, so no request and no bar |
| `!homepoint`, 100 to 230 | 18.1 | 12.6 (c), 13.2 (g) | time not predicted |
| `!homepoint`, 230 to 230 | 30.2 | 12.7 (d) | time not predicted |
| 230 back into 100 | 24.2 | text off 12.9 (e) | time not predicted |

The rule gives the end only relative to 0x05E. The w142 run stored no packets, so its three late ends cannot be computed.
The same commands ended 5 to 17 s earlier here, so the late ends are not a property of the zone or the command.
The w142 frames fit the rule's order: in c3 the last icon frame is 15 s and the last text frame 17 s; in c4 they are 26 s and 29 s.
A slower server queue in that run is the likely cause (inferred).

## Observable specification

- Input: a zone arrival (a new map connection), also into the current zone.
  Output: the client asks for conquest data (c2s 0x05A), and the bar with the centred text is up over the drawn world.
- Input: s2c 0x05E for that arrival. Output: the text ends on that frame. The bar is gone within about 1 s, and the compass returns.
- Input: actors, or no actors, before 0x05E. Output: no effect on the bar.
- Input: s2c 0x01D all-loaded. Output: the bag icon ends, and the left icon if it is still up. The text and the bar stay.
- Input: a position update with no zone change. Output: no bar.

## What Kuluu has

- `SessionState::conquest_world` (`kuluu-session/src/state/apply_connection.rs`) clears on each zone change.
  `apply_conquest` in `apply_character.rs` sets it from 0x05E. The snapshot carries it as `SceneSnapshot::conquest_world`.
- `kuluu/src/view_native/conquest.rs` already sends 0x05A when that value is missing in a zone. No new packet is needed.
- 0x01D all-loaded already raises `AgentEvent::InventoryReady`, if the two icons are added.
- A fix changes `streaming_done` and its caller `publish_zone_arrival` in `kuluu/src/view_native/zone_transition.rs`:
  the Streaming phase ends when `conquest_world` is present for the current arrival.
  `ActorStream`, `joins_zone_population`, and `ENTITY_SETTLE_SECS` then have no use there.
  Keep a long backstop only for a reply that never comes. The longest reference bar seen is 30.2 s after the command.

## Predictions for a fix

- `!pos 147 -49.7 116 100` in zone 100: Kuluu's text ends on its own 0x05E, and the bar within 1 s after it.
  With the queue speed seen here that is 12 to 14 s after the command, not 45 s.
- Walked line 100 to 230: the bar ends on Kuluu's own 0x05E. NPC packets queued before it arrive first, so they are not cut off.
  The earlier walked trial (bar about 33 s, NPCs 1.5 to 3 s before its end) has the same order as cases c, d, and g.
  It stored no packets, so this is inferred.

## Limits

- Not tested: a server that never answers 0x05A, a login arrival, a zone-in event, and a Mog House arrival.
- Only the shared trial server was observed. Another server can order the queue differently; the rule does not depend on the order.
- The character was read back at its start position: Lobbyrone, 248, `17.981 -14.5586 99.83`. The tap was removed.
