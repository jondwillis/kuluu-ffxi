# Chat Filters row 55 "System Lv. 3 (Countdowns)": runsheet for a countdown line (kuluu-next-d3le)

Author: survey-67d9-w31, 2026-12-05. File-only preparation. No client, server or lease was used. Nothing here was run.
Serves gap: "Config > Chat Filters: System Lv. 3 Countdowns, lot results and others' synthesis/fishing results filters" (owner kuluu-next-1yjl.20, residual part Lv. 3 Countdowns).
Run on one local server slot, one hold, with a leased pair (one reference, one Kuluu). Label the result `synthetic provider (not LSB-produced behaviour)` only if an overlay is used; this route needs none.
Pins: reference `4cb22de1`, game `30261102_0`, baseline profile. Server: LSB `73e01519` (the checkout in `build/lsb-server`; the local image digests equal the lock server's, record `local server`, slot and host).

## Why earlier probes printed nothing

- `player:countdown(20)` only draws the 0x075 countdown bar (`lua_base_entity.cpp`, `addCountdown`). It sends no text (w29, w85).
- `/logout` prints no countdown line in the reference (w94, w29).
- Lines are produced by zone dialog messages (`player:messageSpecial`, a TALKNUMWORK packet) that scripts send on a timer.

## Source found: the Time Bomb of the 3, 2, 1... battlefield

Waughroon Shrine (zone 144), battlefield "3, 2, 1..." (BCNM50, `scripts/battlefields/Waughroon_Shrine/3_2_1.lua`, entry item Comet Orb 1177, max 6 players, level cap 50, 30 minutes).
The mob `Time_Bomb` (`scripts/zones/Waughroon_Shrine/mobs/Time_Bomb.lua`) starts a 60 s self-destruct timer when engaged. `onMobFight` sends each player within 30 yalms of it one zone text per phase:

| Seconds left | Zone text id | Text (from the zone `IDs.lua`, `COUNTDOWN_OFFSET` 7694) |
| --- | --- | --- |
| 60 | 7694 | `60.........` (the id comment; later ids and the exact digits are unverified) |
| 30, 20, 10 | 7695, 7696, 7697 | same family |
| 5, 4, 3, 2, 1 | 7698 to 7702 | same family |

The first line prints at the moment of engage (time left is already 60 or less). Phases come one per mob tick, so expect them at about +0, +30, +40, +50, +55, +56, +57, +58, +59 s.
The text comes from the client zone dialog table, so the screen text is what both clients show; record it verbatim. The chat mode is unknown. Read it from the reference `chat_log` (mode and text).
The mob self-destructs at 60 s and can kill the players; use `!immortal` (below). A self-destruct sets the battlefield limit to 0, so the party is ejected at once. `!setbattlefieldtime 1` also ends it.

Fallbacks, if this route fails (not planned in detail):
- Lebros Cavern "Excavation Duty" Qiqirn Mine (`zones/Lebros_Cavern/mobs/Qiqirn_Mine.lua`): `messageSpecial(MINE_COUNTDOWN, n)` at 1, 6, 7, 8, 9, 10, 11 s after the mine spawns, in an Assault instance. Needs assault orders and an instance.
- Monstrosity Feretory return (`globals/monstrosity/relinquish.lua`): `messageBasic(679, ...)` 4 to 1. Needs monstrosity staging.
- A grep for `countdown` over the scripts also lists Ambuscade, Einherjar, Abyssea and Full Speed Ahead timers; none was read in detail and none is planned.

## Static evidence for the row (reference recomp, read as a listing, nothing copied)

- The System Lv threshold is option `0x35` (bits 3-4 of packet byte 5). Row n is ON when the threshold is at least n (`docs/config-option-ids-static-research-20261204.md`).
- The getter at `0x100e4940` has four callers in the pinned image: `0x1007b3d3` (threshold 1) and three in the `0x101de2xx` to `0x101de3xx` block (`0x101de266`, `0x101de309`, `0x101de3cd`, threshold 2). No caller compares with 3.
- So no line class is statically tied to Lv. 3 through that getter. Lv. 1 is the "Check" notices and Lv. 2 the Bazaar notices (w94, paired). Another reader of the setting may exist; the static scan did not find one.
- Consequence: the live run must show whether the Time Bomb lines are hidden by Lv. 3 at all. A line that shows with Lv. 3 ON in the reference is a valid result: record `row 55 hides no countdown line`, and Kuluu matches it if it also shows.
- Known Kuluu difference: the reference raises Lv. 1 and 2 when Lv. 3 turns ON. Kuluu changes each level alone. Read all three rows after each toggle.

## Fixture

1. Hold. `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note kuluu-next-d3le`. Then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-d3le` (baseline). Note slot N and the four ports. Run all later server commands as `local N ...`.
2. Credentials: `python3 scripts/synthetic_provider.py local N creds <leased source> <abs out>` for each leased account. Launch both clients as in `docs/lock-bundle-obdg2-runsheet-20261203.md` section 1: reference with `--reference-profile baseline --window 1280x720`; Kuluu with `scripts/run-client.py --menu-profile baseline --chat-keep-visible` (minimal-ui), `FFXI_KEY_DRIVE`, `FFXI_AGENT_LISTEN=/tmp/<short>.sock`, `--server-ports` from the acquire.
3. Driver: `P="python3 scripts/pair_drive.py --ref-port <port> --agent /tmp/<short>.sock --key-drive <kport>"`. GM lines at most 120 bytes, one per 3 s, each character sends its own.
4. Confirm GM level on the slot: `local N sql "select charname,gmlevel from chars where charname in ('<ref>','<kul>')"`. `!exec` is not needed here; `!pos`, `!additem`, `!immortal` need level 1. Set `XI_CONTROL_PORT` to your leased reference-port before `run-reference.py` (default 54300).
5. Chat readability: reference `chat_log`; Kuluu has no chat query (kuluu-next-j48h), so read screenshots with `--chat-keep-visible`.

## Steps (two battlefield runs: A, row 55 OFF; B, row 55 ON)

Both rows start OFF on both clients. Capture the Chat Filters page (rows 53 to 55) before and after each toggle.

1. Before launch, stage both characters in zone 144 by SQL: `UPDATE chars SET pos_zone=144,pos_prevzone=144,pos_x=-343,pos_y=104,pos_z=-260 WHERE charname IN (...)` (DB pos_y is vertical). Do not use `!pos` to enter: the reference hung at zone download and hit FFXI-4001 on 2026-12-05 (survey-67d9-p70). The Burning Circle `BC_Entrance` is entity 17367784 (target index 744) at -339.6, 104.3, -260.3. Wait for zone-in, capture.
2. Both: `!additem 1177` (13 bytes). A rare item: one orb each. `!delitem 1177` (13 bytes) first if one is left from an earlier run. Capture the bag slot of the orb (agent `snapshot`).
3. Party them. The reference is the inviter: `/pcmd add <Kuluu name>`; Kuluu `/join` (Kuluu `/pcmd add` printed nothing in p22).
4. Both: `!immortal` (9 bytes) once. Verify with a HP capture after the bomb blast; if HP still falls, also `!godmode 1` (10 bytes).
5. Initiator (reference in run A): trade the Comet Orb to the Burning Circle. Reference: `reference_trade.py` or the menu route of `docs/lock-bundle-4y3c-paired-observations-w33-20261204.json` (numpad-, Trade, pick item, right to OK, Enter). Kuluu: agent `npc_trade` with `target_id` 17367784, `target_index` 744, `offer` `[[<orb slot>,1]]`.
   Pick "3, 2, 1..." in the menu by its label. Kuluu may list a third row that shows only a dot (kuluu-next-yxn4.97); choose by label.
6. The other player triggers the Burning Circle and enters. Expect "Entering the battlefield for 3, 2, 1..." (zone text 7610 family) and the 0x075 time-limit box (about 30:00).
   Both must be inside before step 7. If the second player cannot enter, record it and run the observer alone (the party need not be full).
7. Both walk to the Time Bomb (it does not move) and stay within 20 yalms. Capture both views.
8. Reference engages first in run A: `/targetnpc`, `/attack`. In run B, Kuluu engages (agent `engage` with the id that `!getid` prints). One engage per run starts the 60 s timer for the whole battlefield.
9. Capture from engage: reference `chat_log` every 2 s; Kuluu screenshots at +1, +5, +31, +41, +51, then a burst over +55 to +60 (`pair_drive.py burst`). Record each countdown line, its mode, and the second it arrived.
10. After the blast the party is ejected. Capture the zone and the chat.
11. Run B: toggle row 55 ON on both. Reference: 54 downs from row 1, one Enter (row 55 label "System Lv. 3"). Kuluu keeps its last cursor row; read the highlighted label before each Enter. Capture the three System rows on both. Repeat steps 2 to 10 with the other client as initiator.
12. Restore: row 55 OFF on both (capture), `!delitem 1177` on both if an orb remains, restore position by UPDATE after exit, then `/shutdown` each client. Wait 90 s before a relaunch on the same account.

## Expected results and scoring

- Run A: both clients print the same countdown lines (text, order, count). A missing line is a Kuluu defect only if the reference prints it at the same phase.
- Run B: the reference either hides all lines (row 55 filters these messages) or none. Kuluu must match. If the reference hides them and Kuluu shows them, record `needs-fix` (Kuluu does not link System rows to message modes yet, kuluu-next-1yjl.48).
- If neither client prints a line in run A, the battlefield failed to start the timer; record the cause (entry refused, bomb not engaged) and do not score the row.
- Evidence file: `docs/config-chat-filters-lv3-countdown-paired-observations-<actor>-<date>.json` with per-phase text, mode, arrival second, screenshot paths, server slot, host and executable hashes.

## Cleanup

`lock release` for the slot (`local N lock release`), `python3 scripts/lease.py release --all`, `python3 scripts/host_capacity.py release --actor <actor>`. The local slot database is deleted on release, so no SQL restore is needed.

## Open questions

- Whether the second party member can enter after the first trade (battlefield registration rules). Step 6 records it.
- The exact mode of the lines, and digits of phases 2 to 9 (zone text ids 7695 to 7702 are not read from the DAT here).
- Whether the image's `Time_Bomb.lua` equals the checkout (the commit is the one the docs name; confirm from `local N sql` or a map log line `3, 2, 1` on entry).
