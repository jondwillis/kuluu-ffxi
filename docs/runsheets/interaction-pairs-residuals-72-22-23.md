# Interaction pair residuals: invite during synthesis (.72.22) and server weather mid-event (.72.23)

Author: survey-131d-w378, 2026-12-08. File-only preparation. No client, server or lease was used.
Beads: `kuluu-next-f6s0.72.22`, `kuluu-next-f6s0.72.23`. Setup failures it answers: survey-131d-w375 comments on both.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu baseline menu profile.
Every route below that was not seen live is marked `unchecked`. Check it in the first minutes and note the result.

## 0. Choices in one table

| Need | Choice | Basis |
| --- | --- | --- |
| Server | Local slot (`local any lock acquire --note kuluu-next-f6s0.72.22`). Both Beads run in one lease | `.72.23` changes shared weather and time, so no shared server |
| Event | Zone 102 La Theine Plateau, `!cs 227` | w356 ran it on a local slot: the dialogue stayed open for 170 s despite Enter taps. 14 sound requests in the first 10 s. Zone 102 is open plateau |
| Open sky pose | `!pos 480 69 235 102`; the characters start there by SQL (section 2) | Same pose as sky and fog legs in `docs/lock-bundle-8nbt-runsheet-w22-20261204.md` section 4 |
| Daytime | Vana hour 11, set by `!addtime` from the inviter H before either client logs in | Section 2 |
| Inviter (.72.22) | H = `Lobbyrone` (charid 26, account `sv8ref1128`) through `headless_partner.py`. It invites both clients | Used the same way in `docs/damage-display-third-pc-runsheet-survey-131d-t27-20261206.md` |
| Characters | Reference `Surveyref` (charid 9), Kuluu `Surveynat` (charid 10), account pair `svref1111` / `svnat1111` | `docs/trial-characters.json`; slot accounts are private `xs` copies |
| Drive | `scripts/pair_drive.py`, with `XI_REFERENCE_ROOT=<repo>/build/reference-november` | w375 checked `env.weather` and `reference_menu.py` live with it |

Why zone 102 and not the others:
- West Ronfaure 100 has no event for `!cs 1` (w375).
- Qufim 126 `!cs 1` fades to black in 3 to 6 s with no pages (`docs/lock-bundle-4y3c-chunk2-paired-observations-20261203.json` W1). Its own 0x77 and 0x78 weather ops would also mix with the GM weather.
- Zone 231 `!cs 862` has pages and a choice menu but sits in a walled city.
- Zone 80 [S] is permanently dim.
LSB scripts were not read; the event ids come from recorded trials, and a trial result outranks any server script.

Event 227 caveat: w356 never saw it end. Run the weather leg while the event is open (section 6). If page 1 does not appear within 5 s, fall back to event 205 (Carbuncle, index 644, master scene) in zone 102, then to event 210 (map line, appears only when the map is not owned).

## 1. Capacity and lease

1. `python3 scripts/host_capacity.py reserve --actor survey-131d-w378 --pair` (exit 75 means queue). H is a third Kuluu session; count it.
2. `python3 scripts/hub_push.py --sync`.
3. `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.72.22`. Record slot N and the four ports (auth, data, view, search).
4. Credentials, mode 600: `python3 scripts/synthetic_provider.py local N creds survey-ref-login.json /abs/ref.json`, the same for `survey-nat-login.json` to `nat.json` and `survey8-ref-login.json` to `h.json`.

## 2. Server state before any login

Run with all clients down. The statements use the slot's own database; check each SELECT result before the next UPDATE.

```
python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,gmlevel,pos_zone FROM chars WHERE charid IN (9,10,26)"
python3 scripts/synthetic_provider.py local N sql "UPDATE chars SET gmlevel=5, pos_zone=102, pos_x=480, pos_y=69, pos_z=235 WHERE charid IN (9,10,26)"
```

Place the third character a few yalms away if the three overlap: `pos_x=486` for charid 26. Never move zone with `!pos` (t27 note); SQL placement is the route.

### 2.1 Free bag slots (w375 failure 1)

w375: a full 30/30 bag refuses the result on both clients. Raise the capacity and read the used count:

```
python3 scripts/synthetic_provider.py local N sql "SELECT charid,inventory FROM char_storage WHERE charid IN (9,10,26)"
python3 scripts/synthetic_provider.py local N sql "UPDATE char_storage SET inventory=60 WHERE charid IN (9,10)"
python3 scripts/synthetic_provider.py local N sql "SELECT charid,COUNT(*) FROM char_inventory WHERE location=0 AND charid IN (9,10) GROUP BY charid"
```

`unchecked`: the column name `inventory` and that capacity above 30 survives login. If the SELECT fails, use `DESCRIBE char_storage`. Fallback after login: `!setbag 60` (the w234 sheet used `!setbag 35`). Never use `DELETE FROM chars`; use UPDATE for restores (trigger warning in `docs/trial-characters.json`).
Gate: at least 5 free slots per client. Record the used count for both.

### 2.2 Cooking fixture

- Skill: online with `!setskill 56 100` on each client (w375 checked live; 57 is Synergy). Offline route, `unchecked`: `INSERT INTO char_skills (charid,skillid,value,rank) VALUES (9,56,1000,1) ON DUPLICATE KEY UPDATE value=1000` (value is in tenths). Prefer the GM line.
- Items by GM line after login: `!additem 4096 1` (fire crystal) and `!additem 629 1` (millioncorn). Result "ear of roasted corn" (w375, reference-only run, mode 121, about 18 s after OK).
- Recipe check, read-only: `python3 scripts/two_actor_pool.py recipes --crystal fire`.
- GM lines: one per line, 3 s apart, under 120 bytes (`headless_partner.py` limit 120).

### 2.3 Daytime without driving the reference session out (w375 failure 4)

Facts: `!addtime <seconds>` is an absolute offset in map-server process state, not a database row; stopping the stack clears it (`scripts/synthetic_provider.py` `lock_release`). There is no settings key or SQL row for it. Clients read the time at zone-in only. After w375 `!addtime 2957` the map server cleared the reference session while Kuluu stayed up.
Route: set the clock first from H, before the reference and Kuluu log in.

1. Start H (section 3). H is a GM (gmlevel 5 above), in zone 102.
2. Compute the argument for Vana hour 11 with a lead of 60 s (formula from the 8nbt sheet):
   `python3 -c 'import time,sys;T,L,D=map(float,sys.argv[1:]);print(int((T*144-(time.time()+L-1009810800))%3456+3456*D))' 11 60 0`
3. `headless_partner.py send --socket /tmp/h1.sock --chat '!addtime <value>' --read 2`, then `--chat '!time' --read 2`. Read the Vana hour back. One Vana hour is 144 real seconds; the day (06:00 to 18:00) lasts 28.8 real minutes. Keep the whole trial inside hours 8 to 15 (16.8 min) and redo step 2 when it lapses.
4. Only now launch the reference, then Kuluu. Both zone in under the new clock. Do not run `!addtime` again with the reference attached.
5. End: `!addtime 0` is not needed when you release the lease (the stop clears it).
No-GM fallback: choose the start by wall clock. Vana hour now is `((time-1009810800) mod 3456)/144`; at writing time (2026-12-08) it was 17.5. Wait until it is about 8 and run inside the window above.
`unchecked`: that the reference keeps its session when `!addtime` runs before its login. If it is cleared anyway, relaunch it once; the offset persists in the map process.

## 3. Launch order

Use the exact launch lines of `docs/lock-bundle-8nbt-runsheet-w22-20261204.md` section 0 (`FFXI_MOTIONLOG`, `KULUU_UNFOCUSED_CONTINUOUS=1`, `FFXI_AGENT_LISTEN`, `FFXI_KEY_DRIVE`; no `--server` flag). Order: H, clock (2.3), reference, Kuluu.

```
python3 scripts/headless_partner.py launch --credentials /abs/h.json --character Lobbyrone --server-ports <auth,data,view,search> --socket /tmp/h1.sock
python3 scripts/headless_partner.py send --socket /tmp/h1.sock --json '{"cmd":"snapshot"}' --read 3
```

Then the reference and Kuluu, both on slot N ports. Match 1280x720, 30 FPS, weather option and Clipping Plane. Export for every reference helper:

```
export XI_REFERENCE_ROOT=$PWD/build/reference-november XI_CONTROL_PORT=<ref port> FFXI_AGENT_LISTEN=/tmp/survey-131d-w378.sock FFXI_KEY_DRIVE=127.0.0.1:<key port>
python3 scripts/pair_drive.py state --path env.weather
```

Expect tag, weather and `server.pending` for the reference (w375). Record PIDs, the Kuluu commit and the SHA-256 of `target/debug/kuluu`.
After login run the cooking lines (2.2) on each client, then `!setskill 56 100`. Read the bag count again.

## 4. Closed-loop menu driving

The reference keeps a cursor row per menu level, so blind key strings fail (w375). Read after each key:

```
python3 scripts/reference_menu.py --port $XI_CONTROL_PORT
```

Use `levels[-1].row` (1-based, as the tool prints) and the row text. A step is done only when the title or row matches. `pair_drive.py menu-goto LABEL --mirror-ref` does this on Kuluu with readback and sends the reference the same presses (`unchecked` for the Items and synthesis levels). Where text is missing, send one key, read, send the next.

Open the synthesis (both sides): Main menu, Items, move to Fire Crystal, Enter, choose Use. This opens the synthesis grid. Place Millioncorn: the picker, then a quantity control for stacks. Move Right 4 times from slot 1 to OK (route recorded in `kuluu-render-windows/src/hud/synthesis.rs`; Slot(7) Right reaches Cancel; Cancel Up reaches OK).

Kuluu Escape (w375): Escape on the grid moves the cursor to Cancel first. A second Escape on Cancel, or Enter on Cancel, closes it. Escape on the count control returns to the grid and places nothing. `unchecked`: whether the second Escape closes the grid. Read `state --path menu` after each Escape. Do not chat while the Kuluu grid is open: the line failed twice in w375.

## 5. Trial A: `kuluu-next-f6s0.72.22` invite during synthesis

Reference first, Kuluu second, same inputs. Both clients at the open-sky pose in zone 102. Invitee is the client under test; H is the inviter on both runs, so the invite source is identical. Run each side alone; the other client stays idle in the zone.

1. Baseline: `state --path menu`, party flag (`--path party` if present), bag count.
2. Open the synthesis grid (section 4), fill it, move to OK. Capture a frame.
3. Press Enter on OK. Within 2 s send from H: `headless_partner.py send --socket /tmp/h1.sock --chat '/pcmd add Surveyref' --read 1` (Kuluu run: `Surveynat`). If the chat route is refused, use `--json '{"cmd":"party_invite","name":"<name>"}'` (Kuluu partner route, t27 runsheet).
4. Record: the synthesis animation start time, the invite line text and mode and its time (during the animation or after the result), the result line, the invite window or prompt, input focus (`state --path menu`, `ui.cursor`), and party flag before and after.
5. Answer: `/join` on the reference; on Kuluu `{"cmd":"party_respond","accept":true}` on its agent socket or `/join`. Confirm the party list. Then `/pcmd leave`.
6. Timing check: the reference synthesis takes about 18 s after OK. If the invite lands too late, send it 3 s after OK on a second run.
7. Result to record: invite timing versus result line, party formed or declined, synthesis outcome, focus after.

## 6. Trial B: `kuluu-next-f6s0.72.23` weather mid-event

Daytime hour 8 to 15 (section 2.3). Start with `!setweather 0` from H. Both clients at `!pos 480 69 235 102`, pitch 0, look-rot 0, same camera. No menus open.

1. `pair_drive.py state --path env.weather`. Capture frame "before" on both.
2. Reference: `!cs 227` from its own chat. Wait for dialogue page 1 (up to 5 s). Capture "during-1". Do not press Enter more than needed.
3. From H, 3 s apart: `!setweather 1`, capture "during-sunny"; `!setweather 2`, capture "during-cloudy"; the bead names 13 or 12 as rain or snow, also try `!setweather 13` once. Read `env.weather` after each. Clients may need a zone-in for the 0x057 packet; the reference reads `server.pending`.
4. End the event: Enter through the pages. If it never ends (w356: still open after 170 s), record "no end within N s" and capture at +60 s. `unchecked`: a way to release the event without a zone change. A zone change ends it but also resets weather, so use it only after the frames.
5. After the end, send no weather command. Capture "after". Record whether the reference restores the zone weather and whether Kuluu does (as in W1 Qufim, `docs/lock-bundle-4y3c-chunk2-paired-observations-20261203.json`).
6. Repeat on Kuluu with the same GM lines at the same event times. Compare frames of sky and fog, plus `env.weather`.
7. End: `!setweather 0`; stop each client by its own PID; `headless_partner.py stop --socket /tmp/h1.sock`; `local N lock release`.

## 7. Notes for scoring

- Different rows get a reason class (`needs-fix`, `intentional`, `undecided`). Only a paired trial moves a row to matched.
- Defects go to separate BUG Beads. Keep frames, state dumps and logs under `artifacts/<run>/`, not in Git.
- Draft JSONL for `pair_drive.py script`: `build/survey-131d-w378/` (not committed; adjust ports, then run `pair_drive.py script FILE`).

## 8. Corrections from the run (survey-131d-w379, 2026-12-08)

Result file: `docs/interaction-pairs-paired-observations-survey-131d-w379-20261208.json`.
- `pair_drive.py` takes `FFXI_KEY_DRIVE` as the bare port, not `127.0.0.1:port`.
- `run-reference.py` needs `--reference-root build/reference-november` and three `--server-ports`. `headless_partner.py` and `run-client.py` take four.
- `!cs 227` is a long scene (about 55 pages, about 100 s at one Enter every 2 s). It ends. The reference cuts to a cave, so no sky shows. Compare `env.weather.server.pending` on the reference.
- `inventory=60` in `char_storage` survives login. `!setskill 56 100`, `!additem 4096 1` and `!additem 629 1` work on both clients.
- The inviter sends `--json '{"cmd":"party_invite","name":"<name>"}'`. `--chat '/pcmd add'` is plain say text.
- Kuluu opens the grid through Commands > Synthesis > Crystal Synthesis. Items > crystal > Use does not (`kuluu-next-f6s0.72.28`).
- The picker lists end with Ear of millioncorn on both sides. Kuluu does not wrap, so send about 32 Down presses and read the frame.
