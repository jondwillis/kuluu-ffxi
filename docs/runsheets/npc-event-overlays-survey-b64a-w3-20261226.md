# NPC event overlays in one local-server hold: fellow menus, Phantom Gems Box, Abyssea chest, Campaign Arbiter and unions

Author: survey-b64a-w3, 2026-12-26. File-only preparation. No client, server or lease was used.
Beads: `kuluu-next-f6s0.27.15.2`, `.27.25`, `.27.26`, `.27.30`, `.27.61.5`.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`, image `3177d4f6`. Kuluu `--menu-profile baseline`, 1280x720.
Label all evidence `synthetic provider (not LSB-produced behaviour)`.
Every "expect" line below is a prediction from a static read. It is not an observation.

## 0. How the branches were decoded

- Each event was walked from its tag in the pinned event DAT, following every branch (`successors` in `scripts/event_dat_flag_scan.py`, widths from `event-op-widths`).
- Operands were resolved as in `ffxi-event/src/vm.rs`: work slots 0x1002 to 0x1009 are event parameters p0 to p7; bit tests, bit fields and IF kinds follow the handlers there.
- Message ids were read from the zone's English dialog DAT. The recomp was not read; the Kuluu VM rules already cite it.
- Event parameters are per-player local variables set with `!exec` (`synP0`, `synP1`, ...). Zoning clears them; set them after arrival.

## 1. Not producible: propose `retail-only`

| Branch | Cause |
| --- | --- |
| Shami's Trove with a key held: prompts, choice, reward, already-used lines (`.27.30`) | Events 451, 452, 453 are identical 26-byte bodies: open animation, one c2s update, END. They read no parameter and print no text. A key cannot change them. The "choice" is which chest the player talks to. Any prompt, reward or refusal line comes from server messages whose ids are unknown. Talk and animation are already paired. |
| Phantom Gems Box award lines and the server's daily refusal (`.27.25`) | Event 3002 prints nothing after Yes; it ends with option `65536 + row`. No event of the box prints an award or refusal. The retail server's messages and their order are unknown. |
| Phantom Gems events 893 and 897 (`.27.25`) | These are in block 275 of actor key 17723821 and are Excenmille's Trust scene (zone text 18371 onward). They do not belong to the box. The gap text is wrong. |
| Union lines 7378 to 7385 after registration (`.27.61.5`) | Events 460 and 457 print none of them. They are server messages; no server implementation exists. |

Do not add a Shami step to the hold. The gap states are not edited here.

## 2. Ready branches

| Section | Zone, actor | Script (`docs/runsheet-scripts/npc-event-overlays-...`) | Gap |
| --- | --- | --- | --- |
| A | 231, 17723650 Rendezvous Point | `A-rendezvous-231` | `.27.15.2` zone 231 branches |
| B | 231, same | `B-rendezvous-231-levels` | `.27.15.2` level report, item row probes |
| E | 231, 17723820 Phantom gems Box | `E-phantom-gems` | `.27.25` Yes, No, held gem |
| C | 236 17744036, 238 17752323, 243 17772728, 50 16982634 | `C-rendezvous-city` (once per zone) | `.27.15.2` other cities |
| D | 246, 17784983 Abyssea Campaign | `D-abyssea-chest` | `.27.26` full, reduced, empty list |
| F | 87, 17133993 Cordell, C.A. | `F-arbiter` | `.27.61.5` menu, information, union register and transfer |
| G | 82, 17113845 | `G-union` | `.27.61.5` union menus of zone text 7369 to 7381 |

All file names end in `-survey-b64a-w3.jsonl`. Run in the table order: it zones five times less than the table of Beads.

The image ships no `[S]` script for the Bastok Markets officers (`Cordell_CA`, `Hostarfaux_TK` and the others) or for `blank` in Jugner Forest [S].
It does ship `Larkin_CA.lua` (453) and `Roiloux_RK.lua` (450) in Jugner; those start the "no place for civilians" line, not the menu.
So sections F and G need the overlays.

## 3. Setup and first checks (only a server start can validate these)

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`. The clone must contain this runsheet's commit, because acquire stages its overlays.
2. `python3 scripts/synthetic_provider.py local any lock acquire --why overlay --note kuluu-next-f6s0.27.15.2`. Use the printed slot N and `--server-ports`.
3. Creds and clients as in `docs/synthetic-provider.md` Recipe: reference `Surveythrr`, Kuluu `Surveythrn`. Kuluu env `KULUU_TRACE_OUT_IDS=0x05B`.
4. Before login, while both characters are offline:
   - `python3 scripts/synthetic_provider.py local N sql "INSERT INTO char_vars (charid,varname,value) SELECT charid,'Quest[8][160]Prog',1 FROM chars WHERE charname IN ('Surveythrr','Surveythrn') ON DUPLICATE KEY UPDATE value=1;"` (no Abyssea zone-in prompt).
   - `python3 scripts/synthetic_provider.py local N place <char> rendezvous-point-talk-779-781` for each character.
5. Reference packet tap: `python3 scripts/reference_packet_tap.py --port <ref> install --direction c2s --ids 0x05B --payload`. Read it after each script.
6. First check: Talk on the Rendezvous Point. A menu event must start. If not, read the map log for a Lua load error before any other step.
7. Check `!exec` works from both characters (GM permission). If the reference cannot, send its `setLocalVar` as `GetPlayerByName('Surveythrr'):setLocalVar(...)` from Kuluu.
8. Unchecked until live: `blank.lua` and `Cordell_CA.lua` mounts under `[S]` paths load; actor 17113845 is drawn and can be targeted.
9. If the `0x05B` option of one side cannot be read, record it as not observed. Do not infer it from the other side.

Targeting, per section: reference `python3 scripts/reference_target.py --port <ref> --name "<name>"` (check the returned id); Kuluu `/target <name>`.
Scripts assume the target is set and press Enter to Talk. If Enter does nothing on the first try, press Enter again and note it.
The scripts gate on the reference `menu==query`. When a wait times out, one message page is probably still up: press Enter once on both sides and continue with the rest of the file. Do not send blind bursts.

## 4. Positions and staging lines

Send each line from both characters, 2 s apart. All are under 129 bytes.

| Section | Lines |
| --- | --- |
| A, B | `!pos 108.392 -0.199 -11.292 231` |
| E | `!pos 27.7 -0.199 88.35 231` |
| C 236 | `!pos 55.801 8.499 -240.68 236` |
| C 238 | `!pos 135.305 -0.394 -6.296 238` |
| C 243 | `!pos -38.248 0.001 -64.122 243` |
| C 50 | `!pos -102.0 0.0 -66.0 50` |
| D | `!pos -55.55 0.0 -8.5 246` |
| F | `!pos -230.505 -6.0 -62.199 87`, then `!exec GetNPCByID(17133993):setStatus(xi.status.NORMAL)`, then `!pos -230.505 -6.0 -62.199 87` again (zone-in refresh) |
| G | `!pos 71.493 0.398 -7.185 82`, then `!exec GetNPCByID(17113845):setStatus(xi.status.NORMAL)`, then the `!pos` line again |

Cordell and 17113845 have no `status` in `npcs.yaml`, so the server does not send them until `setStatus`. If the second `!pos` does not redraw, use `!zone 230` and back.
Face the actor before Talk; the headings are not checked.

Live notes, survey-b64a-w62, 2026-12-27 (F and G paired in full):
- G: actor 17113845 is untargetable. After `setStatus`, run `!exec GetNPCByID(17113845):setUntargetable(false)`.
- G: mobs attack. Despawn them. Do not use `!hide`; the reference refuses Talk while invisible.

## 5. What to compare and expect

For every step compare: dialog lines and speaker label, menu rows and order, default cursor, and the c2s `0x05B` option.
Known differences that are already recorded (do not re-score): speaker label `???` (`yxn4.98`), the 3-row menu placement (`f6s0.27.15.4`).

### A and B. Zone 231 fellow menu (event 779)

Flow: Talk, "Call for {name}?" (default "Not now."), Yes, one greeting page, "What do you say?".
Top rows: Never mind, Let's chat, quests, battle, appearances, "I need {item}" (13948). The top mask is p1.
Sub-menus return to the top menu with the cursor on Never mind.

| Step | Stage | Expect | Options |
| --- | --- | --- | --- |
| A1 | `rpScen` 5 (p1 0x3E) | Only "Never mind." | none |
| A2 | `rpScen` 1 | Battle (13950: changed my mind, level and style, signals, styles, weapon skills), level report, "I am currently level 30." with "attacker" (13671 + personality) | 7, `0x01000007`, `0x05000007` |
| A3 | `rpScen` 1, `synU2` 62 | Combat styles list shows only "Shield style." | 7, 10, 258 |
| A4 | `rpScen` 1 | Headwear list (13954), row 0 "Your current headwear is fine.", keep line, no further option | 8, 11 |
| A5 | `rpScen` 1 | Fashion (13976), row 5 "None."; record whether 13977 opens or a line prints | 8, 12, 1293 |
| B3 | `rpScen` 3 | level 75, "non-specific" | as A2 |
| B4 | `rpScen` 4 | level 99, "soothing healer" | as A2 |
| B2 | `rpScen` 2 (personality 12) | level 30 report in the personality-12 wording | as A2 |
| B6, B7 | `rpScen` 6, 7 | Record whether an item row shows. Static read: the top mask is p1 only, so the row count may not change | none |

"Not sure" (fashion row 0) is in script C's walk: expect no option after 12 and a return to the top menu. Run it in 231 too with `TAG=z231`.

### C. Other cities (events 347, 903, 10069, 966)

Static read: each event has the same structure as 779 (32 queries, 34 c2s update sites, top mask read from p1), so expect the same rows and options.
Dialog ids differ per zone. Run `rpScen` 1 only.
The second Ru'Lude actor 17772729 is not a fellow menu: its events 10069, 10071 and 10072 are a bare END. Do not run it; record that Talk does nothing only if it is visible.

| Stage | Expect |
| --- | --- |
| `rpScen` 1 | Call prompt, top rows, Battle rows, styles (3 rows after mask 0x38) then Attacker (514) with its line, Appearances, headwear list and keep, fashion list and "not sure" |
| Options | 7, 10, 514, 8, 11, 8, 12 in that order |

### D. Abyssea campaign chest (event 362, `synE` 362, `synP0`)

Event 362 skips gift N+1 when bit N of p0 is set. Each shown gift sends one update with option equal to its number.

| `synP0` | Lines after "Of course!" | Options |
| --- | --- | --- |
| 0 | Gifts 1 to 4 (8687, 8688, 8689, 8690), then 8692 | 1, 2, 3, 4 |
| 5 | Gifts 2 and 4, then 8692 | 2, 4 |
| 15 | 8692 only | none |
| "No thanks." | Event ends; no gift line | none |

Before the query: 8683, 8684, 8685, then "Receive the gifts?" (default "Of course!"). The event also plays `open` and `clos` on the chest.
The retail server's choice of p0 for a repeat claimant is unknown; 363 (already paired) is the other refusal form.

### E. Phantom Gems Box (event 3002; `synP0` bits, `synP1` count)

Rows are gems by bit: bit 0 Shadow Lord, bit 1 Stellar Fulcrum, bit 2 Celestial Nexus. A set bit shows the row. p1 is the "N left" number.

| Step | Stage | Expect | Final option |
| --- | --- | --- | --- |
| E1 | 7, 3 | "Which would you like? (3 left)", three gems and "Never mind."; row 0, "Receive the {gem}?" default No; Yes ends with no line | 65536 |
| E2 | 7, 3 | Row 1, No returns to the list; row 1 again, Yes | 65537 |
| E3 | 6, 2 | Shadow Lord row absent; "(2 left)"; Escape or Never mind. ends | 0 or the cancel value; record it |

### F. Campaign Arbiter (event 457)

Greeting 7195 "Greetings. I am {name}, Campaign Arbiter for the Allied Forces.", then 7196 "What can I help you with?".

| Step | Stage | Rows |
| --- | --- | --- |
| F1 | `synP1` default 29, `synP5` default 65536 | Nothing, Performance assessment, Temporary items, Union registration, Teleportation, Information |
| F2 | `synP1` 13 | Nothing, New Allied Tags, Teleportation, Information |

Information (7197: Nothing, performance, tags, temporary items, Unions) prints 6, 4, 5 and 6 pages (each ends "That is all.") and returns to 7197. "Nothing" ends the event.

Union registration row (server update option 111 first; p2 must be 0, else the event ends):

| Step | Stage | Expect | Final option |
| --- | --- | --- | --- |
| F3 | p0 0 | "Register for a union?" Yes./No. default No; Yes, "Register for which union?" (11848) with Adder 29 members, others 0; Bison | 102 |
| F4 | `synP0` 1 | "What will you do?" (11845) Nothing, Transfer, Resign; Transfer, 7250 "Transfer from your current union?" default No; Yes, union list; None | 109 |
| F5 | `synP0` 65 | Resign: warning 11846 ("resigning from your union"), then 7250 "Resign from..."; Yes | 106 |

The Adder count 29 comes from p1 being both the row mask and the count word. It is expected.

### G. Union officer (event 460, `synP1` 773 = Adder 5, Bison 12)

| Step | Stage | Expect | Final option |
| --- | --- | --- | --- |
| G1 | p0 0 | "Register for a union?" No./Yes. default No. No ends | 999 |
| G1 | p0 0 | Yes, list 7373 (Adder 5, Bison 12), Adder | 1 |
| G2 | `synP0` 1 | 7370 Nothing/Transfer/Resign; Transfer, 7372 "Transfer unions?" No./Yes. default No; Yes, list; None | 999 |
| G3 | `synP0` 65 | Transfer shows warning 7371 first; default No ends. Resign shows 7371, then 7372 "Resign..."; Yes | 999, then 6 |

## 6. Cleanup

`stop_client.py` for both clients, `reference_packet_tap.py ... remove` before the reference stops, `local N lock release`, `lease.py release --all`, `host_capacity.py release`.
The release removes the database, so no row restore is needed.
