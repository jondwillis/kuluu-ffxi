# Shared-server trial run sheet for reachable census gap groups

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-5ef9-w10, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or account was used.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`. Server: `xi-trial` (shared, no `server:lock`) unless a section says otherwise.
Scorer: the coordinator. This sheet does not edit the gap file or the scorecard.
Gaps are matched by exact scenario text. `next_batch.py --mode survey --batches 40 --limit 200` listed the groups at 2026-12-03.
Format model: [mixed lock hold 2 run sheet](lock-bundle-mixed2-runsheet-20261203.md) and [gap 731 run sheet](gap-731-header-icon-runsheet-20261203.md).

Groups left out on purpose: mouse-pointer, solo-gm-targeting, lobby-*, two-client-social and effects-particle (other sessions), and every group that waits for a lock bundle.
Group `solo-town` has no open gap: all 13 of its gaps are scored (indices 610 to 726 in the gap file). There is nothing to run.
Bead status check at writing: no owner Bead below is `in_progress`. Two owners carry an assignee while `open`: `kuluu-next-f6s0.28.22` and `kuluu-next-f6s0.30.6` (both `survey-uncharted95`). Sections 7 and 13 repeat the warning. Ask before taking them.

## 0. Ranking by gaps closable per hour

Hours are the estimates in each section for one pair, after the lease and launch overhead (about 20 min per session, not repeated per group).
"Closable" counts only gaps the section can pair on both clients today. Flagged gaps are in section 17.

| Rank | Group | Section | Closable gaps | Est. hours | Gaps per hour | Note |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | world-zones (pond) | 1 | 1 | 0.5 | 2.0 | client-local, one pose |
| 2 | trial-allegiance-staging | 2 | 2 of 3 | 1.0 | 2.0 | 301 flagged (needs `kuluu-next-ak76`) |
| 3 | delivery-fixture | 3 | 2 | 1.25 | 1.6 | client-local, Mog House box |
| 4 | chat-two-client | 4 | 1 | 0.75 | 1.3 | one pair, closed trial fixture reused |
| 5 | item-storage | 5 | 1 | 0.75 | 1.3 | one character |
| 6 | movement-wall | 6 | 1 | 0.75 | 1.3 | client-local |
| 7 | config-client-local | 7 | 3 of 4 | 2.7 | 1.1 | 812 (pad) unresolved on the reference side |
| 8 | vendor-exchange | 8 | 1 | 0.9 | 1.1 | owner carries an assignee |
| 9 | gamepad | 9 | 1 | 0.9 | 1.1 | needs the virtual-pad reference build |
| 10 | solo-field | 10 | 2 of 3 | 2.0 | 1.0 | 689 flagged (lock); 692 reference-heavy |
| 11 | fishing | 11 | 1.5 of 2 | 2.0 | 0.75 | 778 closes only for "other races" and rod break |
| 12 | party-two-client | 12 | 1 | 1.5 | 0.7 | three accounts |
| 13 | transport-schedules | 13 | 1 | 2.0 | 0.5 | natural 864 s cycle; owner carries an assignee |
| 14 | chocobo-raising | 14 | 0 today (3 when `f6s0.27.7.4` lands) | 2.5 | 0.0 today | Kuluu cannot pass the naming step |
| 15 | chocobo-racing | 15 | 0 | none | 0.0 | both gaps flagged |
| 16 | trial-instance-content (Salvage), job-combat-gm (Trust) | 16 | 0 | none | 0.0 | no proven trigger or route |

Run order for one session on one pair: sections 1, 2 and 3 back to back (all near Southern San d'Oria or Mog House, same two characters), then 4, 5, 6.

## Common rules (apply to every section)

Everything in this block repeats [bead-cycle](../.agents/skills/bead-cycle/SKILL.md) and [environment](../.agents/skills/bead-cycle/references/environment.md). Sections only name differences.

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `python3 scripts/host_capacity.py` (stop when it shows 0 free slots).
2. Lease: `python3 scripts/lease.py acquire --pool pair --note <owner bead>`. Add `acquire --pool kuluu` for a partner account where a section asks for one.
   Add `reference-port:<port>` and `kuluu-keydrive-port:<port>`. Stop on `held by`. Empty pool: `python3 scripts/provision_trial_pair.py --pairs 1 --dry-run`, then run it without `--dry-run`.
3. Log both characters out of every client. Dump: `sh scripts/trial-staging/dump.sh BEFORE.sql '<charids>' '<accids>'`. Keep the dump out of Git.
   Check `select * from accounts_sessions where accid in (...)` and delete stale rows. Stale rows gave `FFXI-3201` at login (w82).
4. Stage, then launch. Reference: `python3 scripts/run-reference.py --reference-profile baseline --accept-agreement ...`. Read the effective settings and record them.
   Kuluu: `python3 scripts/run-client.py --menu-profile baseline --graphics-profile minimal-ui` (Minimum graphics, 30 FPS) for UI rows;
   `--graphics-profile saved` with matched settings for the 3D, timing and motion rows. Record both PIDs. Stop a client with `kill <pid>` (never `pkill -f`).
5. Typing GM lines. Reference: control-port `chat_send`. Kuluu: send `!` lines through the agent-socket chat command.
   Key-drive typing of `!pos` did not run the command (w82). Key-drive typing of `/seekparty` and chat did nothing in zz7.
   `scripts/slash_line.py reference --port P '<line>'` and `scripts/slash_line.py kuluu --key-drive PORT '<line>'` exist; try the agent socket first for `!` lines.
6. GM lines: at most 130 bytes (every line below is under 60), one command per line, each sent once, 2 s apart. Clear the target before commands that act on the target.
   `!pos x y z zone`: `y` is height, there is no rotation argument, and a `!pos` resets the reference camera and heading to 0 (w31).
   After a cross-zone `!pos`, send one second in-zone `!pos` (mixed2 rule).
7. Verification of GM syntax: the LSB sources are not in this checkout (`build/lsb-server` is absent and `vendor/server` has no `scripts`). Lines below come from earlier trial documents that ran them.
   Each section names the document. A line with no earlier run is marked `unrun`.
8. Restore: with both clients offline, `python3 scripts/trial-staging/gen_restore.py BEFORE.sql '<charids>' '<accids>' > restore.sql; sh scripts/trial-staging/sql.sh < restore.sql`.
   Delete `accounts_sessions` rows for both accounts. `chars.gmlevel` is not in the dump set (vendor-storage run): read it before and after. Release with `python3 scripts/lease.py release --all`.
9. Output per section: one JSON, `docs/<group>-paired-observations-<date>.json`, with identities, settings, frames, a row per proposed scorecard line, and the restore proof.
   Tag each result `matched`, `different` with a reason class, or `unpaired`. Do not edit the scorecard or the gap file; comment on the owner Bead.

---

## 1. world-zones: still pond surface (1 gap)

Gap: `world-render: Still pond water surface: La Theine pond (!pos 13.1 20.8 104.6 102)`. Owner `kuluu-next-fk50.15.3`.
Characters: one pair (ref, Kuluu). Both in La Theine Plateau (zone 102). No contact between them is needed.

Prior attempts: w48 looked at the wta4 base, not this pose. w72, w82 framed the waterfall base (`!pos 369.8 51.4 296.8 102`) and saw no spray and no pond.
The avatar filled the frame and the pitches differed (reference 0.002, Kuluu 0.05) in w82. Natural weather ran rain at Vana 10:14.

Staging (both characters, each from its own client):

| Step | Line | Source |
| --- | --- | --- |
| P1 | `!pos 13.1 20.8 104.6 102` | gap text; syntax as w82 (`!pos x y z zone`) |
| P2 | `!pos 13.1 20.8 104.6` (second, in zone) | mixed2 rule |

Ordered inputs (identical in both clients):

1. Wait 20 s for zone-in streaming. Check Vana time is 07:00 to 17:00 and weather is not rain: read the reference `state` and the Kuluu `world_input` weather. If it rains, wait or retry later; do not use `!setweather` on `xi-trial`.
2. Aim both cameras with `scripts/camera_view.py` toward the pond with equal yaw and pitch. Hide the player: put the camera so the avatar is out of frame, or use first person. Read pitch from the reference `d3d8_get_transform(2)` view matrix and from Kuluu `world_input camera.chase_pitch`. Match within 0.02 rad.
3. Capture 10 s at 30 fps in each client (`scripts/capture_windows.py`, same crop). Also capture a still at the start and the end. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.

Expected reference result: unknown, observe. The gap names surface colour, scroll and opacity. The earlier waterfall rows show animated translucent sheets; no still-pond frame exists.
Capture: frames, view matrix, Vana time, weather, effective settings (Clipping Plane equal).
Proposed row: `world-render: Still pond water surface: La Theine pond at !pos 13.1 20.8 104.6 102: colour, scroll and opacity`. If the pond is not framed in either client, record `unpaired` with the frame, as w82 did for the river.
Cleanup: restore the dump (zone and position). Duration: 0.5 h.

---

## 2. trial-allegiance-staging: GM flag precedence and target window (2 of 3 gaps)

Gaps:
- `nameplate: Nameplate GM flag precedence over team allegiance colour` (298), owner `kuluu-next-f6s0.27.2`.
- `nameplate: Conflict team colour in the target window and minimap` (299), same owner.
- `nameplate: NPC allegiance team colour in nameplates` (301): not reachable on `xi-trial`. See section 17.

Characters: one pair (ref R, Kuluu K), each seeing the other. Fixture proven in zz7: Southern San d'Oria (zone 230), about 2.4 yalms apart, both GM level 5.
Pitfall (zz7): staging was typed through the reference chat only, because Kuluu typed chat had no effect. Use the Kuluu agent-socket chat command for `!` lines.
`!setallegiance` with a player name: `!setallegiance <n> <name>`, n in 2..6 (zz7 ran `!setallegiance <n> <name>`). `!setallegiance 1 <name>` restores.

Staging:

| Id | Sender | Line | Note |
| --- | --- | --- | --- |
| A1 | R | `!pos -0.5 -4.5 2 230` | zz7 reference pose; add a second `!pos` after it |
| A2 | K | `!gotoname <R name>` | zz7 used `!goto`; `!gotoname` is in the GM notes |
| A3 | each | `!setallegiance 2 <own name>` | stage value n, then 3, 4, 5, 6 as in zz7 |
| A4 | each | `!togglegm` | visible GM level 7 for gmlevel 5 (gap 731 sheet); `!exec player:setVisibleGMLevel(3)` gives level 3. Run twice to flip back |
| A5 | each | `!setallegiance 1 <own name>` | restore |

Ordered inputs for gap 298 (GM precedence):

1. Both visible GM level 0 (`!exec player:setVisibleGMLevel(0)` on each). Both at allegiance 1. Capture the other character's nameplate (white). Control.
2. K: A3 value 2. R: A3 value 3. Capture remote nameplates in both clients (team colour only; zz7 values: red for 2, blue for 3).
3. K: A4 (visible GM). R: A4. Capture the remote nameplate in both clients while the team value is still set.
4. Repeat step 3 with `setVisibleGMLevel(3)` on both (lower GM level, different colour row).
5. Clear: A4 again, `setVisibleGMLevel(0)`, A5.

Expected reference result: static, unobserved: team colour beats GM colour for a PC (`conflict-nameplate-colour-research-20261202.md`, finding on selector order, "For a PC, the team colour beats GM"). Kuluu draws the GM colour first (research D1). Mark `unknown, observe`.
Capture: crops of the remote nameplate (same crop), the reference `entities` colour field if readable, the packet tap of the last s2c 0x00D (`scripts/reference_packet_tap.py --port P install --ids 0x00D`), `!getvar`-style readback is not needed.
Proposed rows: `nameplate: GM flag over team colour for a remote PC (allegiance 2..6, visible GM level 7 and 3)`; reuse existing row family `nameplate: Conflict/Ballista team colours in nameplates` for the control frames.

Ordered inputs for gap 299 (target window and minimap):

1. With R at team 2 and K at team 3 (step 2 above), each client targets the other (`/target <name>` finds Npc, Mob and Pet kinds only in Kuluu; use the Tab key from the 2.4 yalm pose, or `set_cursor_target` through the agent socket and confirm `world_input` `target.id`; the reference selects by id and checks `game.entity(idx,'ServerId')`).
2. Capture the target window name colour at team 2, 3, 4, 5, 6 in both clients (zz7 saw the reference name draw in the team colour, party colour when in party; Kuluu was not observed).
3. Open the minimap/compass in each client at 10 s and capture dots. zz7 saw no dots in reference frames. Try both clients in a 2.4 yalm pose and with the other character 8 yalms away. If no dot shows in either client, record `unpaired` for the minimap half and score the target half only (split per the skill).

Expected reference result: target window name in the team colour (zz7, reference only). Minimap: unknown, observe.
Proposed rows: `nameplate: Conflict team colour in the target window (allegiance 2..6)` and `nameplate: Conflict team colour in the minimap` (or `unpaired`).
Cleanup: A5 on both, `setVisibleGMLevel(0)`, restore dump. Duration: 1.0 h (zz7 ran the same fixture). Pairs: 1.

---

## 3. delivery-fixture: detail-card badges and the delivery send list (2 gaps)

Gaps:
- `delivery: Rare, Ex and Alt badges on the Auction, Check, Delivery, Shop and Equipment detail cards` (527).
- `delivery: Delivery send list marks items that can be delivered to another character` (528).
Owner `kuluu-next-558`. Characters: one pair. Client-local; the pinned client reads only the item flag word and does not test the account (`item-badge-research-20261202.md`).
The Items-menu card already paired: Alt alone matched. Order Alt, Rare, Ex and the augment cases differ (needs-fix, not repeated).

Item ids with expected rows (DAT flag word, from the research doc): 17008 Alt, Ex; 18924 Ex; 138 Alt, Rare, Ex; 1488 Alt; 86 Rare; 1404 Alt, Rare; 16535 none; 5431 Rare, Ex (and Tmp in the temporary container); 16509 Aspir Knife Alt, Ex.
Reference rule: order Aug, Rare, Ex, Tmp, with Alt drawn one badge width left of the row start. These are source-derived; the Items-menu pair confirmed Alt only. Mark other cards `unknown, observe`.

Staging (SQL with the characters offline, as w58 did; slots must be free in the before-dump and inside the 30-slot bag):
`INSERT INTO char_inventory (charid,location,slot,itemId,quantity,bazaar,signature,extra) VALUES (@c,0,<free>,<id>,1,0,'',NULL)` for ids 17008, 18924, 138, 1488, 86, 1404, 16535, 16509. Pick free slots 8 to 22 (the vendor-storage run used 8 to 16, because 60 to 65 exceed the bag).
Mog House for the Delivery card and send list: set `chars.moghouse=<charid>` (own id) and `pos_zone=230`, pos `0,0,0` offline (GM notes, "Staging characters"). The server answers the delivery box (0x04D) only there.
Restore `pos_zone`, pos and `moghouse=0`.

Ordered inputs (both clients, same order):

1. Equipment card: open Equipment, move the cursor to a slot holding 16509 (equip it with `/equip main 16509` or the menu; level 99 via `!setplayerlevel 99` if the item is refused, unrun on this item), open the item help.
2. Shop card: stand at any vendor in zone 230 (use `!gotoname` on a shop NPC; the exact NPC is `unknown, observe`), open the sell list, open the help for each staged item. Capture the badge row.
3. Auction card: at the Auction House counter in zone 230 (NPC not recorded; `!gotoname` search), open the sell list, and the card for each item. Kuluu does not draw Auction or Check badges (research table); the reference does.
4. Check card: R and K stand 2.4 yalms apart (section 2 fixture), each equips 16509 (17008 is a ball and cannot be equipped), and runs `/check <other>` on the other. Capture the equipment detail of the checked item.
5. Delivery card and send list: enter the Mog House (zone 230 `!pos 0 0 0`), open the Delivery Box, open the send list, move over each staged item, and open the card. Capture the list row marks (Alt vs non-Alt) and the card row.
6. Optional: move 5431 to the temporary container (`!additem 5431` while in a temporary state is unrun), and confirm Alt is absent while Tmp shows.

Capture: per surface a crop of the item card and the list row, in both clients, same crop; badge order, positions, and presence.
Proposed rows (one per surface, reuse `delivery:` family): `delivery: Equipment detail card badges`, `delivery: Shop detail card badges`, `delivery: Auction detail card badges`, `delivery: Check detail card badges`, `delivery: Delivery detail card badges`, `delivery: Delivery send list Alt marks`.
Split rule: a gap closes when all five cards are paired; if one is unreachable, split it as a residual.
Cleanup: restore dump (inventory, `moghouse`, position). Duration: 1.25 h.

---

## 4. chat-two-client: Window 2 idle shrink against Resize Time (1 gap)

Gap: `chat: Window 2 idle shrink versus the Window 2 Resize Time slider value`. Owner `kuluu-next-0v2r`. Characters: one pair; the pair types the lines itself (odd lines Kuluu, even lines reference `chat_send`), as the closed trial `log-window-idle-shrink-default-paired-observations-20261203.json` did. No third client.
Fixture: Bastok Mines (zone 234), both within 9 yalms. Config: Windows > Shared Multi-window Vertical, Window 1 and 2 on, Reactive sizing ON, Maximum lines 10, Minimum lines 0, no Chat Filter Hold.

Pitfall from the prior run: the slider drove Left x30 but the page draws a selected slider fully lit, so the value could not be read. This run must make the value readable: leave the row and read the Window 2 page again, or record the slider fill on a different row selection; capture the page at minimum and maximum.

Ordered inputs (reference first, then Kuluu):

1. Set Resize Time to its minimum; leave the row; capture the page (fill). Same in Kuluu.
2. Run the trial: twelve `/s` lines two seconds apart, alternating clients. Capture each 2 s (reference via control-port screenshot, Kuluu via key-drive screenshot) for 180 s. Record per-frame row counts of Window 2.
3. Repeat with the slider at maximum (capture the page first).
4. Repeat at the default if the default run has not been taken today (the stored default run: reference first loss at 47 to 53 s, then 30 s per row; Kuluu 3 s then 4 to 5 s per row; needs-fix `kuluu-next-0v2r.3`).

Expected reference result: unknown, observe. The previous attempt at an unreadable edit showed the default cadence.
Proposed rows: `chat: Window 2 idle shrink at minimum Resize Time` and `chat: Window 2 idle shrink at maximum Resize Time` (both per client, with the first-loss time and per-row interval).
Cleanup: restore the Config values per launch (isolated settings); restore the dump (positions). Duration: 0.75 h (three 3 min runs plus setup).

---

## 5. item-storage: Taulenne zone-out before the armor-set deposit finishes (1 gap)

Gap: `npc: Taulenne: zone out before the armor-set deposit event finishes`. Owner `kuluu-next-f6s0.24.11.1`. Characters: one pair, one character each, Northern San d'Oria (zone 231).
Recipe: `event-storage-armor-items` in `docs/trial-staging-recipes-20261201.json`.

Pitfalls from the earlier attempt (vendor-storage run 2026-12-01): the recipe's slots 60 to 65 exceed the 30-slot bag. Use free slots 8 to 16. The Taulenne trade-grid automation drifted. Use the agent `NpcTrade` command on Kuluu and the trade grid in the reference by hand.
The server gives the key item on event finish for any option (`onEventFinish`), per the run notes. LSB may complete the trade on option 0, so the reference decides it.

Staging SQL (offline, `@c` per character): Fighter's armor set ids 12511, 12638, 13961, 14214, 14089 into free slots, gil 5000 in slot 0 (the recipe's SQL with slots changed). Delete `char_vars` `[eventStorage]%`.
GM: `!zone 231`, then `!gotoname Taulenne` (zone 231 has no `npc_list` rows in the database). Event 772 opens the deposit, 773 is the retrieval.

Ordered inputs:

1. Trade the five pieces to Taulenne. Capture the confirmation dialog.
2. While the event is open and waiting, send `!pos 0 0 0 230` (a GM forced warp). The row `npc: GM forced warp during an open event closes the event and completes the zone change` already matched for Namonutice; this run targets deposit state, not dialog state.
3. After zone-in, read inventory and key items on both sides (`SELECT` on `char_inventory` and `chars.keyitems` through the docker context, and the in-game Items and Key Items menus).
4. Return to Taulenne and talk: does the claim slip exist, are the pieces still in the bag, can the set be retrieved for 500 gil?

Expected reference result: unknown, observe. LSB holds the trade until finish; a warp interrupts finish. The player is locked during event 772, so only a GM warp or disconnect can zone out.
Capture: inventory and key item readback before and after, dialog frames, any server chat line, gil.
Proposed row: `npc: Taulenne: zone-out before the armor-set deposit event finishes: items and claim slip after re-entry`.
Cleanup: restore inventory, `char_vars`, `chars.keyitems` (hex saved before; `!delkeyitem` leaves the seen bit set, GM notes) and gil. Duration: 0.75 h.

---

## 6. movement-wall: convex wall contact residual (1 gap)

Gap: `movement: Convex wall contact: Kuluu rendered facing, 90-degree tangent, request yaw and seam kick at the zone 230 fountain`. Owner `kuluu-next-0cy.13`. Characters: one pair, solo each, client-local.
Source: `convex-wall-fountain-paired-observations-20261202.json` and `convex-wall-contact-research-20261202.md`.

Identities that matter: Kuluu 3D timing, so use `--graphics-profile saved` at 30 FPS on both sides; host load changed free-run speed in an earlier trial, so record load.
Pitfall: `!pos` has no rotation argument and resets the reference heading to 0. Stage rotation through `chars.pos_rot` plus a relog. Reference control state reports x, y (= `!pos` Z, depth), z (height); heading rad = rotbyte * 2 pi / 256; movement direction is (cos h, -sin h).

Fixtures: fountain centre (119.94, 88.01), radii 4.78 and 3.92, zone 230.
Case A (scored shape, add the Kuluu trace): start (109.2, 0, 86.0) heading 0, hold W 6 s, release, 2 s tail, three runs per client (reference ends near (134.1, 74.8), heading 0.44 to 0.45 rad).
Case B (90 degrees, new): stage the start so the request meets the rim more than 90 degrees from the tangent. Stand (130.72, 0, 88.01) rot 115 (the site check used it); choose rot values by relog.
Case C (seam site): zone 232 stepped rims, stand (-4.23, -8, 22.36) rot 118. Unwalked; check the wall is at least 1 yalm tall (low-wall guard).

Ordered inputs: stage start and rot (SQL and relog), `!pos` to the exact start with a matched Kuluu camera yaw, hold W 6 s, release, capture 2 s; three runs per case.
Capture per 30 Hz frame: reference Lua frame observer (`obs.lua` pattern, x, y, z, heading, camera yaw); Kuluu `RUST_LOG=kuluu_render::self_facing=trace` (rendered yaw, position, travel) plus the published 0x015 heading and `world_input` `self_pose`.
Derived: facing reversal count (yaw step sign change over 1.0 rad within 3 frames), the frame where the path leaves the curve, and the angle between facing and tangent.
Expected reference result: Case A known (path to (134.1, 74.8), heading 0.44). Cases B and C: unknown, observe.
Proposed rows (family `movement`): `Convex wall: Kuluu rendered facing follows the tangent without a reversal (fountain slide)`, `Convex wall: 90-degree tangent, request yaw`, `Convex wall: seam kick at a stepped rim (zone 232)`.
Cleanup: restore `chars` position and rotation from the dump. Duration: 0.75 h for Case A plus B; add 0.5 h for Case C.

---

## 7. config-client-local: Auto-Disconnect and Chat Language Filter residuals (3 of 4 gaps)

Gaps (all owner `kuluu-next-vxne.9.5`, `.9.4` or `.37`):
- `Config > Global: Chat Language Filter toggle retroactivity` (814, `vxne.9.4`).
- `Config > Global: Chat Language Filter masked surfaces beyond chat (search comment, message viewer, whole-line modes)` (793, `vxne.37`).
- `Config > Global: Auto-Disconnect pauses in cutscene and event states and resumes` (813, `vxne.9.5`).
- `Config > Global: Auto-Disconnect gamepad input resets the idle timer` (812, `vxne.9.5`): reference leg unresolved. Run it last.
Characters: one pair. Reference build for idle trials: `/Volumes/Kuluu/src/xi-ref-w101` (idle patch plus virtual pad). It exists on this host. Kuluu: `target/debug/kuluu`, isolated minimum profile for idle trials.
Prior evidence: `config-autodisconnect-langfilter-w101-20261203.json`; static rules `config-langfilter-autodisconnect-static-research-20261203.md`.

### 7a. Language filter retroactivity and masked surfaces (814, 793)

Staging: launch the reference with `--game artifacts/survey-f8a8/w101/pg/30261102_0` so the retail `vulgar2.dic` is mounted (w101). Config > Global Chat Language Filter ON (default). Word: `bitch` (masked to `?????` in shout and yell by the reference; mild words pass).
Pitfall: the Kuluu received chat window is not drawn in the minimum-profile frame (w101). Use `--graphics-profile saved` for this run, or read the agent-socket chat events and capture the window explicitly.
Kuluu sends lines through the agent socket with explicit kinds (shout 1, yell 26).

Ordered inputs for 814 (static contract: masking runs at log write, so a toggle affects only later lines):
1. Reference sender is the second character; for a single pair, the Kuluu side sends and the reference reads, then swap. Each side: `/sh` and `/y` lines with the word, 30 s apart, each side once with the filter ON.
2. After a masked line is visible, open Config > Global and turn the filter OFF; scroll the log. Do the old lines change?
3. Send the same word again (now unmasked). Turn the filter back ON; send a third line. Capture all three states, and the older lines.
Expected: static says old lines stay masked and the new line after OFF is unmasked; reference unobserved. Mark `unknown, observe` for Kuluu (static contract: Kuluu applies no mask, `vxne.37`).

Ordered inputs for 793 (surfaces):
1. Set a search comment containing the word (Config or `/seek` text entry). Read the Search window of the other player.
2. Set a message title with the word in the message viewer and open it. Whole-line category names (13 to 16, 28) are the system-log modes in the static table.
3. Capture ON and OFF for each. Another player's word lists need lock bundle `kuluu-next-ak76`; do not claim them.

Proposed rows: `config: Chat Language Filter toggle does not rewrite earlier lines`, `config: Chat Language Filter masks the search comment`, `config: Chat Language Filter masks the message viewer title`.

### 7b. Auto-disconnect pauses in event and cutscene (813)

Staging: Auto-Disconnect 10 min on both (Config > Global item 3, 600 s). Warning at period minus 60 s: `Auto-disconnect in 60 seconds.` (warning near 9:00, expiry near 10:00).
Ordered inputs (per client):
1. Control: no input, record warning and expiry times (the w101 control is `warning at +540`). Skip if the control from w101 is accepted (same build; it is, for menus).
2. Event: at T0 + 8:30 start an NPC event that can be held open (any dialog waiting for Enter, for example `!zone 230`, then talk to a town NPC), and hold it past 10:30. Then finish it. Record whether a warning appears, and when the next warning comes after the finish.
3. Cutscene: repeat with a scripted cutscene (home-point teleport is untimed in w101; use `!cs <id>` if a safe id is on record, `unknown, observe`; otherwise use the first-zone-in cutscene).
4. KO: reference no warning while the K.O. menu was open (w101). Kuluu warned at +539 and disconnected (`kuluu-next-no2u`). Do not repeat.
Expected: static: modes 0x70, 0xe0, 0x80 and the exit from 0x40 pause the timer; KO menus pause. Resume gives a full new period (static, unobserved). Mark each leg `unknown, observe`.
Capture: warning and expiry epoch seconds from chat logs on both sides; ending dialog; whether a disconnect occurred. After a disconnect expect the 12 to 15 min relogin block; keep the second character off that account.
Proposed row: `config: Auto-Disconnect pauses during an open event and restarts a full period after it`.

### 7c. Auto-disconnect pad press (812, run last)

Reference route: the virtual pad (`gamepad_attach`, button press) did not reset the timer and may not feed the guest idle path (w101). Needs a real pad or a different injection route before this gap can be scored. Try: attach, press a button at T0 + 3:00 and compare the warning time; if no reset, try axis movement; if neither works record `unpaired` with the cause and file the harness need. Kuluu leg known: south button after the warning cancelled the expiry.
Duration for section 7: 7a 0.8 h, 7b 1.4 h, 7c 0.5 h. Total 2.7 h. Cleanup: Config is isolated per launch. Restore the dump; delete `accounts_sessions` rows. Do not leave Auto-Disconnect on.

---

## 8. vendor-exchange: Ancestry Moogle equipment exchange (1 gap)

Gap: `npc: Ancestry Moogle: exchange eligible gender-specific equipment`. Owner `kuluu-next-f6s0.28.22` (open, assignee `survey-uncharted95`; ask first).
Characters: one pair, Port San d'Oria (zone 232). Position: `!pos 75 -16 -119 232` (ran in zz9; zone 232 draws no geometry in the reference, which is not scored).
Source: `ancestry-moogle-followup-paired-observations-20261202.json` (race change events), `ancestry-moogle-research-20261202.md` (trade path), recipe `race-change-ancestry`.
Server: the race-change menu is destructive. Never choose Yes at query 12251. Trade only.

Staging (offline SQL or `!additem`): female Dancer's Tiara 16139 (exchanged for male 16138 in the earlier pair, receipt shown in both). For the ineligible mix add 16535 Bronze Sword. For the full-bag case, fill the 30 slots (SQL on `char_inventory`; read the count first, `unknown, observe`).
GM lines: `!pos 75 -16 -119 232` (zz9), `!additem 16139`, `!additem 16535` (`!additem <id> <qty>` takes a quantity; `!delitem <id>` deletes a whole stack).

Ordered inputs (both clients):
1. Trade 16139 to the Moogle. Capture the receipt (item-obtained line). Done before; repeat only as the control.
2. Trade 16535 (ineligible). Capture the reply.
3. Trade a mix of 16139 and 16535. Capture.
4. Cancel the trade window before accept. Capture inventory.
5. Fill the bag, trade 16139. Capture the refusal and that the piece is not lost.
6. Ask to inspect: talk, choose Yes at the check query (not the race-change Yes) and read the list. The 12258 and 12259 list lines need a server message, which the trial server does not send (zz9: count param 236 stays above 0). Record as `unpaired`.

Expected reference result: unknown, observe. The static rule: onTrade swaps eligible Dancer's and Maxixi pieces (id minus 1 for male, plus 1 for female) with no startEvent.
Proposed rows: `npc: Ancestry Moogle exchange: ineligible item refusal`, `npc: Ancestry Moogle exchange: cancel keeps items`, `npc: Ancestry Moogle exchange: full bag keeps the piece`.
Cleanup: restore inventory from the dump. `char_vars` `[RaceChange]Eligible` and `Last` must not change here. Duration: 0.9 h.

---

## 9. gamepad: first-person stick camera under mixed X/Y settings (1 gap)

Gap: `config: Gamepad stick camera under mixed first-person X/Y Normal/Inverted, first-person mixed X/Y mouse drag, and stick camera rate per second`. Owner `kuluu-next-lg9.5`. Characters: one pair, Bastok Mines (zone 234).
Source: `lockon-analog-mixed-stick-paired-observations-20261202.json`; `virtual-gamepad-trial-route-20261202.md`.
Reference app: `/Volumes/Kuluu/src/xi-ref-vpad` (virtual pad commands). Launch: `scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-vpad --virtual-gamepad --controller-trial-seed --reference-profile baseline`. Kuluu: key-drive gamepad axis seam, Standard keyboard preset, Minimum 30 FPS.
Pitfall: key-drive cursor drags do not engage in first person, so the mouse-drag part needs another driver; leave it as a residual split. The right stick feeds only with `--controller-trial-seed`.
Pitfall: the reference sampled `right_x` as 0 without background events (static fix: `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1`, still unverified as a launch change).

Ordered inputs:
1. Set first-person X Normal and Y Inverted in Config > Mouse/Cam. (both clients, by keys). Verify by screenshot.
2. Enter first person. Tilt the right stick: up, down, left, right, one diagonal (0.7, 0.7), each for 1.0 s, 1.0 s rest. Record yaw and pitch deltas at 30 Hz: reference `d3d8_get_transform(2)`; Kuluu `world_input camera.chase_yaw` and `chase_pitch` (Kuluu yaw has the opposite number sign to the reference; the stored rows used that convention).
3. Swap to X Inverted and Y Normal. Repeat.
4. Hold a full-deflection stick for 2 s and derive camera rate per second.
Expected reference result: unknown, observe. The third-person run matched in sign and showed Kuluu cutting both axes to about 0.7 on a diagonal; do not predict first person.
Proposed rows: `config: Gamepad first-person stick camera sign under X Normal/Y Inverted`, `... under X Inverted/Y Normal`, `config: Gamepad stick camera rate per second`. Mouse drag stays a residual.
Cleanup: restore both Config settings to Inverted/Inverted (the earlier default) and verify by screenshot. Duration: 0.9 h.

---

## 10. solo-field (2 of 3 gaps)

### 10a. Locked-on analog 150 degrees in open ground (781)

Gap: `movement: Locked-on analog stick travel at 150 degrees and its mirror in open ground, and the Kuluu result after the classifier change`. Owner `kuluu-next-dwfc.7.1`. One pair, Bastok Mines (zone 234), target Tami (index 74).
Route from w28: reference virtual pad (`gamepad_attach`, `gamepad_axis left_x/left_y`, Y down, 1.0 s hold); Kuluu key-drive gamepad axes; same build as section 9.
Pitfall: the earlier start (46, -68.2) hit the wall at x about 43.5, 2.5 yalms behind the start. Choose a start at least 6 yalms from any wall behind the 150 degree path. Both walls and Tami positions are `unknown, observe`: verify with `!pos x y z` and the reference motion log before the trial.
Staging: `!pos 54 0 -68.2` (the w28 start was `!pos x 0 -68.2` without a zone; the height argument was 0 and the engine snapped to the floor). Lock on to Tami; verify the red `Locked` label pixel count before each trial.
Ordered inputs: for each of 150, -150, 135, -135 degrees (stick vector (sin, cos) from facing), hold 1.0 s, release; 3 runs; samples at about 30 Hz (travel angle clockwise from east over the first 0.5 s, speed over motion onset to last change).
Expected reference result: travel angle follows the stick (32, 60, 113 deg measured at 30, 60, 120 deg); the 150 case is unknown, observe, speed unknown. Kuluu currently snaps to 133 deg and 3.6 y/s.
Proposed row: `movement: Locked-on analog stick travel at 150 degrees (and its mirror) in open ground`. Expect `different` / `needs-fix` (`dwfc.7.1`) unless the classifier change has landed.
Duration: 0.7 h.

### 10b. Ferry and airship route spline playback, kind 0x3E (692)

Gap: `transport: Ferry and airship route spline playback (kind 0x3E): in-cutscene interpolation, airship routes and cabin rows`. Owner `kuluu-next-f6s0.30.1`. One pair, no lock.
Route (w36 section 657): Selbina ferry to Mhaura. Schedule: arrives Vana 06:40, departs 08:00, 16:00, 24:00. Docked window 80 Vana minutes, 3.2 real minutes. A cycle is 19.2 real minutes.
Staging: `!addkeyitem 101` (ferry ticket), `!zone 248`, `!pos 32.5 -2.5 -45.5 248` (the return-trip position; the dock position is `unknown, observe`). Gil 200 by SQL if the ticket is bought at Lucia (`!pos 30.552 -2.558 -30.023`, event 221).
Ordered inputs: wait at the dock; board in the departure window; ride to zone 249. Sample at 1 Hz or better from the board event: ship entity position and heading (0x00E, via `reference_packet_tap.py` in the reference and `world_input` in Kuluu), model selector, route and compass rows, deck backdrop motion, arrival time, camera after zone-in.
Expected reference result: unknown, observe (stored: boarding and ride timeline paired; spline interpolation inside the cutscenes is open).
Proposed rows: `transport: Ferry departure cutscene ship path (kind 0x3E interpolation)`, `transport: Ferry arrival cutscene ship path`, `transport: Ferry cabin and route-chart rows`. Airship routes need a Port Jeuno crossing (a direct `!zone 223` is not a crossing), so leave airship as a residual.
Cleanup: `!delkeyitem 101` (read `chars.keyitems` hex first; the seen bit stays), restore position and gil from the dump. Duration: 1.3 h with two cycles.

Not run here: `Weather table 2 selection (fin1..dar1) per zone` (689). Flagged in section 17.

---

## 11. fishing (about 1.5 of 2 gaps)

Source: `fishing-paired-observations-20261202.json`, `fishing-gap-research-20261202.md`. Fixture proven by survey-fish1: Selbina bank (44.5, 1.04142, -44.5) rot 64; Willow rod 17391 and Little Worm 17396 in the bag; fishing skill row set; one pair of Hume M characters (sv3 pair).
Staging (SQL offline, the survey-fish1 stage): rod 17391 equipped in range slot, bait 17396 quantity 60, skill row 20.0. Place by `chars` row, not by `!pos` alone (the stored fixture used rot 64).

### 11a. Disconnect during the release phase on Kuluu (779)

Gap: `craft: Fishing cleanup: disconnect during the release phase on Kuluu`. Owner `kuluu-next-dqg`. One Kuluu character only (the reference side is done).
Ordered inputs: cast and bait a fight; give up with Esc (status 62) or wait the fight timeout; kill the Kuluu process by its own PID 1.2 s after the status 62 message (not during the fight); wait out the server relogin block (12 to 15 min); relog; type `/fish`; confirm the cast reaches status 56.
Expected reference result: after relogin the arrival is idle (status 0) in Selbina, no gauge, `/fish` casts (done, reference).
Capture: status trace (agent-socket events), sign-in screen state, any message. Also repeat the block-message check: the reference shows `Error code: FFXI-3201 Same character is already logged in...`; Kuluu returned silently to the sign-in screen (needs-fix, not in this gap).
Proposed row: `craft: Fishing cleanup: disconnect during the release phase (Kuluu relog idle, /fish casts)`. Use the relogin wait for 11b with the other pair.
Duration: 0.5 h plus the 15 min block.

### 11b. Release delay for other races and rod break (778, partial)

Gap: `craft: Release delay for rod break, monster and fsh7-9 results and other races`. Owner `kuluu-next-f6s0.29.4`. Reachable part: other races (the earlier pair was Hume M, 62 matched, 60 differs) and rod break (status 60: reference 5.31 s, Kuluu 3.5 s on Hume M). Not reachable: monster and fsh7-9 results (no way to force them; see section 17).
Staging: a second pair with a different race: `python3 scripts/provision_trial_pair.py --pairs 1 --race <N> --place 248:44.5,1.04,-44.5,64`, or an offline `chars` race change. Race ids are `unknown, observe` (check the race enum). Pick races with different fishing motion lengths: Galka and Tarutaru are the extremes (`unknown, observe`).
Ordered inputs: for each race, at least 10 casts, with three give-ups (status 62 after Esc), three timeouts and three rod breaks (Enter held 3 s: status 60). Record status 62 or 60 to idle time on both clients.
Expected reference result: delay equals the result motion length (fsh2 to fsh6) and depends on race and result (static research); the constant 3.25 s is not a client rule.
Proposed rows: `craft: Fishing release delay after status 62 for <race>` and `craft: Fishing release delay after status 60 (rod break) for <race>`.
Duration: 1.5 h for one race.

---

## 12. party-two-client: party battle music inside and beyond 45 yalms (1 gap)

Gap: `audio: Party battle music for a party-claimed monster inside and beyond 45 yalms`. Owner `kuluu-next-zm81`.
Route: `open-gap-routes-20261202-w36.md` section 621. Zone 93 Ruhotz Silvermines (field zones have no spawns on `xi-trial`). Monsters `Sapphirine_Quadav` 17158192 to 17158197 near (-41, 0, 41), (-37, 1, 39), (-38, 1, 43), (-26, 1, 53).
Characters: three accounts. A (engager) is a headless Kuluu on a second pair; B (observer) is the reference character, then the Kuluu character. Run B reference first, then B Kuluu, with the same A. Both in one party.
Reference audio logging: `scripts/run-reference.py --reference-profile baseline --silent-audio` with `FFXI_SOUND_LOG=1` on the instrumented root `/Volumes/Kuluu/src/xi-ref-audio` (exists). Kuluu: `--sound`, private `audio.json` master 0.0, `RUST_LOG=info,audio=info`. Normalise with `scripts/audio-event-log.py`.

Staging lines:

| Id | Sender | Line | Source |
| --- | --- | --- | --- |
| M1 | A and B | `!zone 93` | w36 |
| M2 | A | `!immortal` | w36 |
| M3 | A | `!pos -41 0 41` | w36 |
| M4 | A | `!getid Sapphirine_Quadav` | w36 (`unrun`: confirm output) |
| M5 | B | `!pos -41 0 71` | w36 (`if walkable`); else any ring at 30 yalms from `!where` |
| M6 | B | `!pos -41 0 101` | 60 yalm ring, unverified |
| M7 | A and B | `!changejob WAR 99` | unrun syntax; job WAR or MNK, level 99 |

Ordered inputs: A and B join a party in the clients (A invites, B joins). A targets the quadav and engages; B stays unengaged at 30 yalms for 20 s, then 44, 46 and 60 yalms. Control: B not in party at 30 yalms (expect slot 2, the solo battle track).
Expected reference result: slot 3 (party battle) inside 45 yalms, zone slot 0 or 1 beyond, slot 2 for the control. Fade 1 s out, about 4 frames silence. Source-derived and unobserved.
Capture: each music open event (`.bgw` log), B to mob distance (both clients' positions) at each switch.
Proposed rows: `audio: Party battle music for a party-claimed monster at 30 yalms`, `... at 60 yalms`, `audio: Solo battle music control (not in party)`.
Cleanup: restore `chars` (position), `char_stats`, `char_jobs`, delete `accounts_parties` for all charids, `char_effects`. Duration: 1.5 h.

---

## 13. transport-schedules: airship attendant reports (1 gap)

Gap: `transport: Airship timetable attendants: remaining terminals, docked departure and imminent reports`. Owner `kuluu-next-f6s0.30.6` (open, assignee `survey-uncharted95`; also tracked by lock bundle `kuluu-next-vw15`). Ask before taking it.
Finding that changes the route (h39 spec, Kuluu VM on the pinned DATs): the attendant text is a pure function of event param 0. Param 0 comes from the server schedule, which on `xi-trial` follows the real clock: the phase cycle is 864 real seconds (6 Vana hours). So a pair talking to the same attendant at the same time sees the same param; no `!addtime` and no lock is needed, only waiting for the cycle position.
Terminals and first param 0 at which the opening text changes (Kuluu VM output, unobserved; the reference runs the same bytecode):

| Terminal | Zone, actor, event | Sequence (param 0, text) |
| --- | --- | --- |
| Louis | 232, 17727597, 763 | 0 arrive 3 h; 32 arrive 2 h; 176 arrive 1 h; 320 arrive under 1 h; 400 arrive soon; 464 depart under 1 h; 552 depart soon; 608 arrive 4 h; 752 arrive 3 h |
| Bodaway | 236, 17743895, 45 | 0 arrive soon; 32 depart under 1 h; 120 depart soon; 176 arrive 4 h; 320 arrive 3 h; 464 arrive 2 h; 608 arrive 1 h; 752 arrive under 1 h; 840 arrive soon |
| Kameel | 240, 17760328, 193 | 0 arrive 4 h; 120 arrive 3 h; 264 arrive 2 h; 408 arrive 1 h; 552 arrive under 1 h; 632 "Please hurry" arrive; 696 depart under 1 h; 776 "Please hurry" depart; 832 arrive 5 h; 840 arrive 4 h |

Bruno 364, Majjih 261, Shey 303, Martin 628 and Nazar 703 are unchecked. Port Bastok and Kazham scripts exist in LSB 73e01519 (earlier notes). San d'Oria and Kazham use the client clock opcode 0x83, which Kuluu skips (Bead filed), so the San d'Oria sample may differ for that reason, not the schedule.
Staging: `!zone 236` (Port Bastok) or `!zone 240` (Port Windurst) or `!zone 232`; then `!gotoname <attendant>`. Both characters stand beside the attendant.
Ordered inputs: both clients start the talk within 1 s of each other (the Windurst arrival sample showed 5 Vana hours / 12 Earth minutes in both). Choose the target phase from the table, read the server phase from the real clock (`unix_time mod 864` is the Jeuno departure rule; the attendant phase offset per terminal is `unknown, observe`; read it from the first param seen). Capture the opening line and the minute/minutes singular and plural form.
Expected reference result: per the table, unobserved. Two ports in one 15 min wait each.
Proposed rows: `transport: Port Windurst Kameel docked departure report (under 1 h and Please hurry)`, `transport: Port Bastok Bodaway arrival and departure phases`, `transport: Airship attendant imminent report (soon)`.
Cleanup: restore position from the dump. Duration: 2 h for two terminals and four phases. Closes the gap only if it names all remaining terminals; otherwise split the rest.

---

## 14. chocobo-raising (3 gaps, Kuluu leg blocked today)

Gaps (all owner `kuluu-next-f6s0.27.7.9`): `activities: Chocobo raising: condition, care plan and schedule windows`, `... give-up and retire choices`, `... report clock and menu cursor memory`.
Blocker (flag in section 17): Kuluu cannot pass the naming step (`word list empty`, naming blocked) and condition, care, schedule and give-up were not reachable on Kuluu (zz33). `kuluu-next-f6s0.27.7.4` (opcode 0xAA calendar split) is open. Try the GM debug menu (event 827 or 862 on the VCS_Debug actor 17719346) to reach those windows without naming; `unknown, observe`.
Characters: one pair. Trainer Hantileon (actor 17719570, zone 230); also Zopago (234, 17735824) and Pulonono (241, 17764419).
Recipe: `chocobo-raising-forget`. Egg 2312 by `!additem 2312`. Lethe Consomme 2568 and Potage 2569 forget with 25 per cent chance.
Pitfalls: do not hand-write `char_chocobos` rows (derived columns interdepend); use the debug menu. The Kuluu trade window path is unpaired; zz33 drove it through the agent `npc_trade` command. Stop Kuluu by PID: a logout request is ignored while naming is open.
Stage SQL: `docs/trial-staging-recipes-20261201.json`, recipe `chocobo-raising-forget` (egg 2312 and feed items); set `@c`.

Ordered inputs (reference first, with the reference captures stored in zz33 as reference-only baselines: condition 251, schedule 250 and 254, care 243 and 242):
1. Deliver the egg, raise through hatch and naming.
2. Chick stage: open the condition screen and note rows; open the care plan and schedule windows; capture each.
3. Give-up: choose give-up and retire from the trainer menu on the disposable chocobo; capture the confirmation and result.
4. Report clock: open the report twice and capture the clock text; reopen the trainer menu twice and note the cursor row.
Expected reference result: stored reference frames exist (zz33, `chocobo-raising-paired-observations-20261202.json`); give-up and report clock are `unknown, observe`.
Proposed rows: `activities: Chocobo raising condition screen rows`, `... care plan and schedule windows`, `... give-up and retire choices`, `... report clock text`, `... trainer menu cursor memory`.
Cleanup: `char_chocobos` is in the dump set; replay the restore (it deletes the raised chocobo). Duration: 2.5 h.

---

## 15. chocobo-racing (2 gaps, both flagged)

No run is proposed. See section 17.
Chocobet recipe, if the Kuluu legs unblock: `chocobo-circuit-grandstand` in `docs/trial-staging-recipes-20261201.json` (`!addkeyitem 908` pass, 100 gil per quill, ticket 2479, 900 s cycle: bets close +47 s, start +359 s, end +555 s).

---

## 16. trial-instance-content (Salvage) and job-combat-gm (Trust dismissal)

No run is proposed. Neither gap has a known trigger or route. See section 17.

---

## 17. Gaps not reachable as written

| Gap (scenario text) | Group | Reason | Name in `needs` |
| --- | --- | --- | --- |
| `nameplate: NPC allegiance team colour in nameplates` | trial-allegiance-staging | LSB has no producer for an NPC allegiance byte on `xi-trial`; needs a synthetic 0x00E with the allegiance set (provider says `synthetic-provider`). | `kuluu-next-ak76` (lock bundle: packet injection). Fixture Bead for the 0x00E NPC allegiance recipe is missing; create one if `ak76` has no member for it. |
| `world-render: Weather table 2 selection (fin1..dar1) per zone` | solo-field | Needs one chosen weather per run (`!setweather`, lock server only) and the caller of `SetWeatherTable` is untraced; w58 saw no table 2 selection on natural weather. | `kuluu-next-8nbt` (in_progress, `implement-d353-water`); trace Bead `kuluu-next-7m8.22` is the owner |
| `activities: Chocobo raising: condition, care plan and schedule windows`, `give-up and retire choices`, `report clock and menu cursor memory` | chocobo-raising | Kuluu cannot pass the naming step (word list empty, naming blocked); the windows are unreachable on Kuluu (zz33). | `kuluu-next-f6s0.27.7.4` (opcode 0xAA); also `kuluu-next-f6s0.27.7.6` and `.7.7` change the hatch and scenes. Reference-only runs can be taken now as one-sided rows. |
| `activities: Chocobet: view odds, purchase a ticket and redeem it` | chocobo-racing | Kuluu stops at the quill numeric entry (opcode 0x71 sub 0x11) and draws no toteboard; paired purchase and redeem cannot run on Kuluu. The reference leg needs the race schedule cycle and `ENABLE_CHOCOBO_RACING` (the triage says `xi-trial` scripts are present; the recipe says lock server). | `kuluu-next-yxn4.7` (number input, open) and `kuluu-next-f6s0.27.46` (render toteboard, open). Fixture `kuluu-next-f6s0.27.8.1` is closed. |
| `activities: Chocobo Racing: combine same-type race trophies into one display` | chocobo-racing | Michaela has no script in the image and `item_basic` has no race-trophy rows; only the Talk events 404/405 are injectable (paired as synthetic). Trade-based combine is not producible. | `kuluu-next-9mxi` (event-overlay bundle) after a Trade-capable Michaela overlay Bead is created; no such Bead exists (`bd search Michaela` finds only `kuluu-next-1p9h`). |
| `content: Salvage: time limit, cells and floor progress after entry` | trial-instance-content | After `!instance 7300` nothing prints in either client. No trigger for the time-limit lines, cell use or floor transfer is known, and the LSB scripts are not in this checkout (docker context for `xi-trial` is remote). The `!exec ...:setProgress(15)` form is unverified. | An observation Bead that reads `zones/Zhayolm_Remnants/instances` on the deployed image and names a trigger (create it; `kuluu-next-f6s0.27.73` is the owner and cannot be its own need). |
| `trust: Trust dismissal messages and model despawn on battlefield entry` | job-combat-gm | No battlefield is shown reachable with a Trust. Orb battles need Burning Circle trade staging in both clients; Bastok Markets and Adoulin refuse Trust magic ("You cannot call forth alter egos here"). Mog House entry with a Trust is not producible (T2 in tr1). | A route Bead naming one trust-eligible outdoor battlefield with a key-item entry (create it); `kuluu-next-f6s0.51` is the owner. |
| `config: Config > Global: Auto-Disconnect gamepad input resets the idle timer` (reference leg) | config-client-local | The reference virtual pad did not reset the timer (inconclusive; it may not feed the guest idle path). Needs a real device or another injection route. | `kuluu-next-vxne.9.5` and a harness Bead for pad input into the guest idle path (create one). Section 7c tries the route once. |
| `craft: Release delay for rod break, monster and fsh7-9 results and other races` (monster and fsh7-9 part) | fishing | No way to force rare results (monster, fsh7-9) on `xi-trial`; the gap text asks for "a provider to force them". The other-race and rod-break part runs (section 11b). | A fishing result provider Bead on the lock server (create one); none exists. |

Already blocked and not listed: `North Gustaberg kt river line from its floorless pose` waits on `kuluu-next-9wsn` (open). `Config > Global: Chat Language Filter masked surfaces` leg for other players' word lists waits on `kuluu-next-ak76`.
