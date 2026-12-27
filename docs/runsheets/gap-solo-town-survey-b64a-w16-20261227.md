# Open solo-town gaps: one paired shared-server run

Author: survey-b64a-w16, 2026-12-27. File-only preparation. No client, server, lease or build was used.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `vendor/server` HEAD `73e01519` (`git show HEAD:<path>`; the checkout is sparse).
Every "Expect" line is a prediction from the named source. It is not an observation.
"Unchecked" marks a fact that only a live step can confirm.

## Common steps

- Lease a pair, claim the owner Bead, snapshot the `chars`, `char_jobs`, `char_vars`, `char_skills` and `char_points` rows.
- Start the script with `python3 scripts/pair_drive.py preflight`. Keep GM lines 2 s apart. `!pos` takes `x y z zone`.
- Targeting: `scripts/reference_target.py --port <ref> --name "<name>"` and Kuluu `/target <name>`.
- State paths below are `pair_drive.py` paths. Record a `golden` only from the reference side of a paired run.
- Frame bursts: `scripts/burst_capture.py`. `pair_drive.py` has no `burst` verb.
- Restore: close menus, undo grants, restore job and position, read the rows back.

## Run order

| Block | Zone | Gaps (Bead) |
| --- | --- | --- |
| A | any town or field | Magic submenu (`zdd.32.44`), Job Levels (`zdd.9`), Cancel New Adventurer (`zdd.111`), /jump (`1yjl.131`), equipment models (`djvk`, `dwfc.5.2`) |
| B | 230 | Namonutice (`f6s0.52`), plaza ground (`fk50.210`), nameplate (`r023`) |
| C | 231, 232 | guild advice (`f6s0.29.9`), held run (`0cy.30`), Festive Moogle (`f6s0.27.28`) |
| D | 235, 236 | patrol NPC, two gaps (`wws.16.3.1.1.1`), compass height (`rvly.37`) |
| E | 248, 80 | self target ring (`2rzb`), Miliart Sigil (`f6s0.35.11`) |
| F | own menus | static-alias windows (`f6s0.85`) |

`kuluu-next-uv06` (actor lighting) is held by `implement-084c`; its Bead records an accepted match. It is not in this run.
The Harvest Festival gap needs a settings overlay. It is in the local-server runsheet.

## A. No zone requirement

### A1. Magic submenu on a Blue Mage with Trust (`kuluu-next-zdd.32.44`)
- Gap: "menus-level-2: Quick Commands > Magic submenu rows and order ...".
- Start: `!changejob BLU 75`, `!addspell 896` (first id in `commands/addalltrusts.lua`).
- Inputs: F1, Enter, choose Magic. Read every row; do not choose one.
- Compare: `menu_stack.top.label`, `cursor.label`, row list, captures. Golden `quick-magic-blu-trust`, paths `menu`, `cursor.row`.
- Expect (Bead note): the reference showed 8 rows, White Magic to Geomancy and Trust. Kuluu showed 7 in an older note.
- Restore: `!delspell 896` when the snapshot had no Trust; job back.

### A2. Job Levels with locked jobs (`kuluu-next-zdd.9`)
- Gap: "status: Status > Job Levels on a character with locked jobs ...".
- Start: log out. On the two leased characters set `char_jobs.unlocked = 126` (schema default, the six basic jobs).
  The current job must be a basic job. Own fixture rows are allowed on the shared server.
- Inputs: Status > Job Levels; page every row; close. Then `!changejob DRK 1`, reopen.
  Unchecked: that `!changejob` sets the unlock bit. If not, set `unlocked = 382` (bit 8 is DRK) offline.
- Compare: `menu`, rows, captures of locked and new rows. Golden `joblevels-locked`, path `menu`.
- Expect: unknown in both.
- Restore: log out and write back the snapshot `char_jobs` row.

### A3. Cancel New Adventurer Status, Yes (`kuluu-next-zdd.111`)
- Gap: "help-desk: Cancel New Adventurer Status answered Yes ...".
- Start: characters whose new-adventurer marker shows. The server flag is bit `0x04000000` of `chars.settings`, clear while new (`mmo.h` `SAVE_CONF`).
  The census also asks for bit `0x01000000` (mentor unlocked); it is not needed for this row. Unchecked why the census names it.
- Inputs: Help Desk > Config > "Cancel New Adventurer Status." > Yes (`docs/help-desk-paired-observations-20261201.json`).
  Arm the c2s tap first: `reference_packet_tap.py --port <ref> install --direction c2s --ids 0x0DC --payload`; Kuluu `KULUU_TRACE_OUT_IDS=0x0DC`.
- Compare: `chat`, `menu`, `cursor.row`, own name marker in a capture, the dim state of the row on reopen, the c2s payload.
- Expect (same doc, earlier reference survey): Yes dims the row and sets bit `0x04000000`.
- Golden `cancel-new-adventurer`, paths `menu`, `cursor.row`.
- Restore: log out, `UPDATE chars SET settings = <snapshot>`.

### A4. `/jump` start time and refusal (`kuluu-next-1yjl.131`)
- Start: any field, both standing still. `--timing` on both launchers.
- Inputs: `motion_trace.py` on self in both, c2s tap on `0x11D`. Type `/jump`; repeat 5 times, 3 s apart.
  Refused case: `!jail <name>`, then `/jump` in Mordion Gaol.
- Compare: hop start minus Enter, hop count, motion transitions, the refusal line.
- Expect: reference starts 0.17 to 0.27 s before c2s `0x11D` (Bead). `0x11d_jump.cpp` refuses a jailed player with `CannotUseInArea` and sends no `0x11E`.
  A client that starts the hop before the reply therefore can play it anyway.
- Restore: `!pardon <name>`; check position and nation home, then `!pos` back.

### A5. Alternate armor sets with a gun (`kuluu-next-djvk`)
- Start: a Hume male pair (race 1). `!changejob RNG 30`, `!additem 17248` (Arquebus, level 22, `item_weapon.sql`), equip it in range.
- Inputs: after equipment is set, `!setplayermodel 1 <slot>` for slots 4, 5, 6, 7, 8. Stand, then run 3 s. Repeat with model 7.
  Command form is `!setplayermodel <model> <slot>`; slots 4 to 8 are head to feet. An equip change overwrites it.
- Compare: fixed third-person camera; captures of idle and run; gun visibility and any ground prop.
- Expect (`docs/ranged-weapon-scale-observations.json`): no visible ranged prop on the ground in either client.
- Restore: relog or re-equip; `!delitem 17248`; job back.

### A6. Equipment model id out of range (`kuluu-next-dwfc.5.2`)
- Start: any leased pair; capture each client's view of itself and of the partner.
- Inputs: `!setplayermodel 4095 4` (head index past the table), capture; `!setplayermodel 4097 4` (body nibble in the head slot, since the server adds `0x1000`), capture; repeat for slot 5.
- Compare: captured drawn slot; `entities[name=<self>]` look fields. Golden `model-out-of-range` on those fields.
- Expect (Bead static read): the reference draws slot model 0; Kuluu unchecked. The gap's scope is the drawn slot only.
- Restore: relog.

## B. Southern San d'Oria (230)

### B1. Namonutice at a low fame level (`kuluu-next-f6s0.52`)
- Start: `!setfamelevel 0 2` (area 0 is San d'Oria; unchecked), then `!pos 87 0 105 230`. Namonutice 17719499 is at (86.965, 0, 108.110) (`npcs.yaml`).
- Inputs: target Namonutice, Enter, page to the end.
- Compare: `chat`. Golden `namonutice-fame2`, path `chat`.
- Expect (`npcs/Namonutice.lua`): event 31 with the fame value as its parameter. The matched row used fame 9.
- Restore: `!setfamelevel 0 <old level>`, or write back `char_profile`.

### B2. Plaza ground colour (`kuluu-next-fk50.210`)
- Start: `!pos 58 2 -0.5 230` after a fresh login.
- Inputs: same camera (`camera_view.py`), capture at once and 30 s later. Zone to 231 and back, capture again. Repeat after `!pos` without relog.
- Compare: ground pixels in the three states; record Vana hour and weather from `preflight`.
- Expect: the earlier reference frames showed one flat colour that changed with time (`artifacts/survey-b64a-w4/ko/ref-raise-burst.png`). Cause unknown.
- A golden does not fit; this is a pixel comparison.

### B3. Name lettering at other window shapes (`kuluu-next-r023`)
- Start: any matched pose with one NPC name and the partner name in view.
- Inputs: three launches of each client: 1280x720, 960x720, 720x720. Reference `--window WxH`; Kuluu `FFXI_WINDOW_SIZE=WxH`.
- Compare: `scripts/ink_metrics.py` text width, cap height and stem at each shape.
- Device scale 1x: Kuluu has no launch override. It needs a 1x display, or a small capture-only env for `scale_factor_override`.
  Leave that part open when the host has a 2x display only.
- Expect: the reference sizes names across by window width and down by window height (`docs/nameplate-size-observations.json` settings note).

## C. Northern San d'Oria (231) and Port San d'Oria (232)

### C1. Woodworking recipe advice and image support at rank Recruit (`kuluu-next-f6s0.29.9`)
- Start: `!setcraftrank woodworking 1`, `!setskill woodworking 12`, `!setgil 5000`.
- Inputs: `!pos -183.75 11 252 231`, talk to Ramua 17723430 (at -183.750, 11.999, 255.770): advice row, Recruit tier, one recipe.
  Then `!pos -183.32 10 266 231`, talk to Ulycille 17723428 (at -183.320, 10.999, 269.651): read the quote, decline, talk again, accept.
  Unchecked: the standing points (3 yalms south of each NPC).
- Compare: `menu`, `cursor.row`, `chat`, gil, status icon. Golden `ww-advice-recruit`, `ww-support-quote-recruit`.
- Expect (recipe `craft-image-support-advice`, server scripts): the advanced quote is higher at rank 1 than the rank 0 value of 30 gil.
  A 2026-11-24 reference-only note saw Recruit and 60 gil.
- Restore: `!setcraftrank woodworking 0`, skill and gil from the snapshot, remove the support effect.

### C2. Held run at a low and uneven frame rate (`kuluu-next-0cy.30`)
- Start: `!pos 142.849 0 140.075 231` (stored corner start, golden `terrain-cathedral-corner-end-impl-cc-w-z`).
- Inputs: aim with `camera_view.py` (reference `--look-rot 228.8` corner, `208` open ground), hold `numpad8` 3 s. Three rates each:
  normal (`--timing`), capped (Kuluu `--fps-cap 15`, reference `--fps-divisor 4`), stalled (`kill -STOP <own pid>` 0.3 s, `-CONT`, three times).
  Add held `numpad4` and `numpad6` 2 s on open ground at 15 FPS and at the normal rate (Bead note).
- Compare: end point and heading; position per c2s `0x015`; distance per second. Golden `heldrun-lowfps`, paths `player.position.x`, `player.position.y`.
- Expect: the normal-rate corner end is matched within 0.25 yalm. The held 4 and 6 end points differed at 15 FPS.
- Unchecked: the SIGSTOP stall is a new method; confirm the client resumes before you use its result.

### C3. Festive Moogle red Pell, Items category (`kuluu-next-f6s0.27.28`)
- Start: `!pos 70.6 -16 -116 232` (Moogle 17727622 at 70.641, -16.000, -118.589), `!additem 8714`.
  `!setplayervar <name> [GUILD]currentGuild 2` (the script passes this value minus 1; unchecked that 2 is Woodworking).
- Inputs: trade 1 red Pell (`scripts/reference_trade.py`, Kuluu trade window), choose Items, page every row, cancel at the confirm query.
  Trade again, choose one guild reward, confirm.
- Compare: `menu`, `cursor.row`, rows, `chat`, inventory. Golden `festive-red-items`.
- Expect (`globals/festive_moogle.lua`): cancel prints ITEM_RETURNED and keeps the Pell; category 3 rows grant currency.
- Restore: `!delitem 8714`, currency and `char_vars` from the snapshot.

## D. Bastok (235, 236)

### D1. Patrol NPC walk loops and entry phase (`kuluu-next-wws.16.3.1.1.1`, two gaps)
- Start: `!pos -238 -2 58 235`, Zon-Fobun 17739841 (the w143 run). `--timing` on both. Quiet host: check load first.
- Inputs gap 1: `motion_trace.py` on the actor in both at once for 300 s. Count completed `wlk0` loops per yalm of a steady walk.
- Inputs gap 2: capture the first motion (a) after zoning in, (b) after `!costume`-free look change (none exists for an NPC: unchecked), (c) after a talk event with another NPC ends.
- Compare: loops times loop length per yalm; clip, entry phase and drawn point for gap 2.
- Expect (w143): walk keys per yalm 17.9 reference, 16.9 Kuluu at 29 samples per second. Over 5 percent low confirms a difference.
- The look change needs a server-side look write on the NPC. Use `!exec` on a local server, or leave that sub-case open.

### D2. Compass dot vertical gate (`kuluu-next-rvly.37`)
- Start: zone 236. Hilda 17743936 is at (-159.641, -10.535, 16.276); Sawyer 17743887 is at (-160.159, -7.480, 15.809) (`npcs.yaml`).
  The two are 0.7 yalm apart across and 3.05 in height. `!pos -150 -7.48 16 236`, then `!pos -150 -10.535 16 236`.
  Second pair: Gudav 17743915 (y 1.407) and Dehlner 17743928 (y 4.898), 0.9 yalm apart.
- Inputs: stand at each height for 10 s, look at the compass; capture and crop it.
- Compare: which dots draw and their alpha. Golden `compass-vertical`, paths `zone.id`, `player.position.x`, `player.position.z`, plus captures.
- Expect: unknown. Unchecked: floor support at both standing points, and that both NPCs publish.

## E. Other zones

### E1. Self target ring on a stair lip (`kuluu-next-2rzb`)
- Start: `!pos 17.752 -14.5586 59.993 248` (stair lip) and `!pos 16.65 -14.284 54.0 248`
  (poses of `docs/stage33-live-checks-implement-084c-w725-20261226.json`; unchecked that the second is flat).
- Inputs: F1 (self target), same camera pose, capture; Escape.
- Compare: ground ring presence and placement, overhead marker, target window.
- Expect: Kuluu draws a gizmo ring (`target_ring.rs`). Reference unknown.
- Restore: none.

### E2. Miliart Allied Sigil bonus (`kuluu-next-f6s0.35.11`)
- Start: recipe `sigil-miliart` in `docs/trial-staging-recipes-20261201.json`: `!addkeyitem 924`, `!addcurrency allied_notes 5000`,
  `!setallegiance 1 <name>` if nation allegiance differs, `!pos 107 1 -31 80`. Miliart, T.K. 17105519 is at (106.656, 1.000, -30.415).
- Inputs: talk, choose a bonus, cancel at the prompt. Talk, choose a bonus, accept. Talk again while the effect is active.
- Compare: `menu`, `cursor.row`, `chat`, Notes balance, status icon and time. Golden `sigil-accept`, `sigil-repeat`.
- Expect (recipe): accept debits notes and shows the icon; the repeat branch differs.
- Restore: `!delkeyitem 924`; restore notes, allegiance and `chars.keyitems` from the snapshot.

## F. Static-alias windows not yet paired (`kuluu-next-f6s0.85`)

- Source: `docs/static-alias-reaudit-plan-survey-8d0c-20261208.json` (pool 185; excluded groups lobby, monstrosity, besieged, campaign, colonization, conquest).
- First (desk, 10 minutes): list the excluded-group aliases and drop those a matched window row already shows.
- `raid1` and `raid2` need an alliance of four or more characters. Run them with the three-client fixture, not here.
- `inspect` needs a partner: `/check <partner>` on both, then compare rows, order and placement.
- Lobby-group windows are covered by the lobby gaps. Conquest, Besieged, Campaign and Colonization open from the map or Region Info rows.
  Unchecked: which of them a town character can open.
- Compare: rows, order, grouping, placement. `pair_drive.py capture`.
