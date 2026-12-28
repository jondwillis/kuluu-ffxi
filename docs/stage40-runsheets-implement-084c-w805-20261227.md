# Stage 40 live checks: six runsheets

Written 2026-12-27 by implement-084c-w805 from the commits of `implement-084c-stage39..implement-084c-stage40`
(at `caf678daa`), their Bead notes and the stored records. Nothing here ran live.
Reference pin `4cb22de1`, game `30261102_0`, baseline profile, 1280x720.
[The stage 39 runsheets](stage39-runsheets-implement-084c-w805-20261227.md) still apply to the stage 40 build.
This file does not repeat their cases. Run stage 39 sheet 1 once on the stage 40 build, not on both builds.

## Contents

- [Before dispatch](#before-dispatch)
- [Allocation](#allocation)
- [Common setup](#common-setup)
- [Sheet 1: big-merge regressions](#sheet-1-big-merge-regressions)
- [Sheet 2: Mog House](#sheet-2-mog-house)
- [Sheet 3: linkshell and Link List](#sheet-3-linkshell-and-link-list)
- [Sheet 4: magic lists, Search area, casting pane, sound](#sheet-4-magic-lists-search-area-casting-pane-sound)
- [Sheet 5: bazaar](#sheet-5-bazaar)
- [Sheet 6: synthetic event queries](#sheet-6-synthetic-event-queries)
- [The reference was never observed: the pair must run](#the-reference-was-never-observed-the-pair-must-run)
- [Stage 39 cases whose expected result changes](#stage-39-cases-whose-expected-result-changes)
- [Commits with no live case](#commits-with-no-live-case)
- [Notes that disagree](#notes-that-disagree)

## Before dispatch

The coordinator does these steps once. The workers run no Cargo command.

1. Merge this file's branch into `implement-084c-stage40`.
2. Merge `main` and `survey-b64a-w30` too. The scorecard rows and records of surveys w25, w27, w28 and w29 are on `main`;
   those of w30, with its two trial characters, are only on `survey-b64a-w30`.
3. Run the tests that the Bead notes list, then `cargo.py check --workspace --tests`, Clippy and the wasm viewer build.
   Almost all of stage 40 was committed uncompiled.
4. Build one `kuluu` executable. Give its path to each worker as `<BIN>`, and hold its `build:` lease.
5. Dispatch sheet 1. Dispatch the others after case 1.1 passes, in the order 2 to 6.

## Allocation

| Sheet | Server | Characters (Kuluu / reference) | Zones | Cases |
| --- | --- | --- | --- | --- |
| 1 | shared `xi-trial` | Trialak / Trialar | 100, 102, 230 | 7 |
| 2 | shared `xi-trial`, own-character rows | Surveyfoun / Surveyfour | 230 Mog House | 7 |
| 3 | shared `xi-trial` | Shadenative / Shadecheck | 230 | 2 |
| 4 | shared `xi-trial` | Surveynat / Surveyref | 79, 230 | 6 |
| 5 | shared `xi-trial` | Trialadk / Trialadr | 230 | 3 |
| 6 | local, `--why overlay --zones 70,235` | Surveythrn / Surveythrr | 70, 235 | 2 |

Shared sheets hold account leases. Stage 39 sheets 3, 4 and 8 use other or the same names; a lease serialises them.

## Common setup

Use [the stage 39 common setup](stage39-runsheets-implement-084c-w805-20261227.md#common-setup): reserve, leases,
launch lines, `PD`, `<M>`, `<E>`, the end-of-sheet block and the default tolerance.

- `Kuluu only` means that the reference half is stored. `paired` means that the reference must run.
- Pointer input goes through key-drive on one connection:
  `printf '{"cursor":[x,y]}\n{"button":"left","down":true}\n{"button":"left","up":true}\n' | nc 127.0.0.1 <K>`.
- Restore every character's zone, position, job and equipment at the end of a shared sheet.
- Write one record, `docs/stage40-checks-sheet<n>-<A>-<date>.json`.

## Sheet 1: big-merge regressions

Shared server, Trialak (Kuluu) and Trialar (reference), leased. Sign-in and creation are stage 39 sheet 1.

### 1.1 Zone-in, logout and second login

`kuluu-next-f6s0.24.29`, `kuluu-next-2jj0.36`. No new scorecard row. `Kuluu only`. Commit `9d5f722f1`.

- `!zone 100`, `!zone 230`. Press `PD --side kuluu key printscreen`, then at once `PD --side kuluu slash '/logout'`.
- Log in again from the character list.
- Pass: the second login reaches the zone with all HUD, music and input. No `Screenshot saved.` line appears after the second login.
  `/garden` outdoors still opens the Mog Safe chooser on this second login. The Mog Menu Gardening row is in case 2.6.
- Matched rows at risk: `/garden with no argument, outdoors`, `Logout to the character list reuses the first sign-in`.

### 1.2 Screenshot files with windows hidden

`kuluu-next-2jj0.36`. Matched row `Screenshot key with windows hidden: album file and save confirmation`. `Kuluu only`.

- `PD --side kuluu key scrolllock`, then `key printscreen printscreen --gap 0.3`, then `key scrolllock`.
- Pass: two files with `a` and `b` suffixes, each followed by `Screenshot saved. (n/200)` after the file exists.
  No frame over 100 ms in the log at the presses (launch with `FFXI_PERF_TRACE=1`). That limit is this runsheet's proposal.

### 1.3 Combat pose

`kuluu-next-ptu4.14`. Matched rows `Engaged idle stance between auto-attack swings` and
`Attack swing: torso and leg motion during the strike`. `paired`: the frames of `kuluu-next-qt5o` are not on this host.

- Unarmed (hand-to-hand), zone 100, engage a mob. Capture 6 s of idle and swings in both clients. Disengage, then `!zone 102`.
- Pass: the same wide bent-knee idle with fists up, the same `btl0`/`btl1` and `at00`/`at10` motion. Disengage returns to the
  normal stance. No actor stands frozen, and the other character's swings animate in Kuluu.
- Also get aggroed by a mob. Pass (`kuluu-next-ewrp`): the red line still runs from you to the mob.

### 1.4 Map screen input

`kuluu-next-7m8.43`. No new row. `Kuluu only`.

- `/map`, zoom in and out, hold each pan key for 2 s, open Markers, Escape twice. Also open Map from the main menu.
- Pass: zoom and pan move while held and stop on release; the player does not walk; Escape returns to the world.
- `PD --side kuluu golden menu-nov-root-map-w426 --check` at the main menu row,
  `menu-nov-l2-map-top-w439` with the map open, `region-map-cursor-keys-player-still` on a region map.

### 1.5 Pointer on the map and on dialog choices

`kuluu-next-2kgx`, `kuluu-next-7m8.43`. Matched rows `Game pointer sprite over world and actors`,
`Game pointer glides to the focused menu row after a menu closes`. `Kuluu only`. The window must have focus.

- `!zone 230`, `!cs 862`. Move the pointer over each choice row, then click one.
- Pass: hover moves the dialogue cursor to that row, and the click confirms it once.
- Then the same on a Mog House Moogle menu row in case 2.1, and on the open `/map`: the pointer sprite draws over the map.
- A frame of the dialogue is unchanged from the reference layout (title, rows, cursor).

### 1.6 Music start line

`kuluu-next-zm81.45`. No row. `Kuluu only`. Launch with `--sound --master-volume 0.001`, `RUST_LOG=info,audio=info`.

```
!exec player:changeMusic(0,143)
```

- Pass: the log shows `audio: bgm 143 started (5852160 frames` and `loop_frame=Some(140028)`, and no hitch over 100 ms.

### 1.7 Position sent with an event participant request

`kuluu-next-f6s0.18.11.8.2.1.10`. No row yet. `Kuluu only` against the Bead's recorded reference rule.

- Launch with `RUST_LOG=info,map_packet=trace`. Start an event whose actors load after the start, not a zone-in scene:
  `!zone 230`, `!cs 862`.
- Pass: each datagram with a c2s 0x016 also carries 0x015, and the event plays and releases control.
- If event 862 requests no participant, record that and use another in-zone event. No event is recorded for this.

## Sheet 2: Mog House

Shared server, Surveyfoun (16, Kuluu) and Surveyfour (15, reference), leased. Charid 15 keeps `GodMode=1`: send `!godmode`
before a menu check and again before logout.

Fixture, offline, as `docs/mog-house-joblist-paired-observations-survey-b64a-w28-20261227.json`:
set `chars.moghouse` to the character's own id and `pos_zone` to 230. Both own 1F houses hold a bed (2) and a planted
Brass Flowerpot (217). Dump both characters first and restore by UPDATE.

### Smoke

Both zone in to their Mog House. Talk to the Moogle: the menu opens. Pass: no crash, the pot and bed draw.

### 2.1 Up wraps on the root menu

`kuluu-next-f6s0.24.43`, row `Mog House Moogle menu: Up on the first row wraps to the last row`. `Kuluu only`.

- Cursor on Storage, Up. Then Down.
- Pass: Up selects Remodel; Down returns to Storage. Click one row with the pointer (case 1.5).
- Also: an NPC option list still clamps at the top.
- Reference half: `artifacts/survey-b64a-w28/up1.jpg`.

### 2.2 Remodel: cursor on reopen

`kuluu-next-f6s0.24.44`, row `Mog House Remodel list: cursor on reopen`. `Kuluu only`.

- Remodel, move to the Bastokan style, Escape, open Remodel again. Pass: the cursor is on `No changes`.
- Reference half: `artifacts/survey-b64a-w28/rm5.jpg`.

### 2.3 Remodel: help bar and request

`kuluu-next-f6s0.24.46`, row `Mog House Remodel: Help window while Make changes? is open`.
`kuluu-next-f6s0.24.45`, row `Mog House Remodel: c2s 0x0CB Param1`. `Kuluu only`.

- Launch with `KULUU_TRACE_OUT_IDS=0x0CB`. Remodel, pick the Bastokan style. Capture. Then Yes.
- Pass: no Help window frame while `Make changes?` is open. The 0x0CB payload is `05 01 68 02`.
- Then choose the style the house had before, and Yes, to restore it.
- Reference half: `artifacts/survey-b64a-w28/rm6.jpg`, `rm9.jpg`.

### 2.4 Remove All with a growing plant: No

`kuluu-next-f6s0.24.47`, row `Mog House Remove All with a growing plant asks before disposing of it`. `Kuluu only`.

- Layout, Escape to its menu, Remove All, Yes to `Clear away all furniture?`.
- Pass: `Dispose of what is currently growing?` with No selected. No: bed, pot and plant stay, `char_inventory` exdata is
  unchanged and no c2s 0x0FB leaves (`KULUU_TRACE_OUT_IDS=0x0FB`). Escape does the same as No.
- Reference half: `artifacts/survey-b64a-w28/ra0.jpg`, `ra2.jpg`, `ra3.jpg`. The Yes branch is in the paired list below.
- Do not answer Yes in Kuluu until that branch is observed; it destroys the plant.

### 2.5 Layout view typed commands

`kuluu-next-1yjl.133`, row `Layout view typed commands outside the gated set: reference runs, refuses, errors or ignores them`.
`Kuluu only`.

- In the Layout view, type every word of `artifacts/survey-b64a-w28/layout-sweep.jsonl` through the chat route
  (`PD --side kuluu chat '<word>'`). `PD slash` closes menus and leaves the view.
- Pass: each word gives the same line and log mode as its `ref` column, or the same silence. For run words, check the effect:
  `/heal` rests, emotes play, option commands toggle.
- Gate words stay refused. `/assistj /assiste /party /linkshell /tell /magic /jobability /clock /map` stay as matched.

### 2.6 Gardening entry and view

`kuluu-next-f6s0.24.29`. Matched rows `Mog House > Gardening: opens the Mog Safe / Mog Safe 2 chooser` and
`Gardening: flowerpot list, close pot camera and Moogle line`. `Kuluu only`.

- Moogle menu, Gardening, a safe, the flowerpot list, a pot, Examine, Exit. Then `/garden`.
- Pass: the chooser opens both ways, the close pot camera and the Examine line are unchanged.
  `PD --side kuluu golden first-pick-mog-curator-beside-p8spi --check` is not this case; use frames.

### 2.7 `/layout` and `/garden` after a second login

`kuluu-next-f6s0.24.29`. Matched row `/layout and /garden in the own Mog House`. `Kuluu only`.

- `/logout` from the Mog House, log in again, `/garden`, Escape, `/layout`, Escape.
- Pass: both open. Restore the fixture afterwards.

## Sheet 3: linkshell and Link List

Shared server, Shadenative (Kuluu) and Shadecheck (reference), the pair of survey w29. Record:
`docs/linkshell-party-paired-observations-survey-b64a-w29-20261227.json`; dump: `artifacts/survey-b64a-w29/fixture/before.sql`.
Other sessions' members share the linkshell, so list rows can shift. Act only on your own pair.

### Smoke

Commands, Linkshell, Link List on both. Pass: both lists open and close.

### 3.1 Member menu rows on No.1 and No.2

`kuluu-next-mwmc.3.9`, rows `Link List member menu on a No.2 list viewed by the shell holder: dim To Sack and Kick rows` and
`Link List To Sack on a No.1 list for a member whose pearl is in No.2`. `Kuluu only`.

Kuluu holds the shell here, the reverse of some stored frames. Wear the shell and the pearl in these slots:

| Owner shell | Member pearl | Pass on Tell / To Sack / Kick | Stored frames in `artifacts/survey-b64a-w29/b2/` |
| --- | --- | --- | --- |
| No.2 | No.2 | on / dim / dim | `member-menu_*`, `after-tosack_*`, `kick-enter_*` |
| No.2 | No.1 | on / dim / dim | `no2-no1-member1_*` |
| No.1 | No.1 | on / on / on | `no1-no1-member2_*` |
| No.1 | No.2 | on / dim / on | `ref-no1-member_*` |

- Enter on each dim row. Pass: no c2s 0x071 or 0x077 (`KULUU_TRACE_OUT_IDS=0x071,0x077`), and the item is unchanged.
- Owner viewing itself, and the pearl holder viewing the owner, on No.2: Tell only.
- Do not Enter on an enabled Kick.

### 3.2 Compass and clock under the Link List

`kuluu-next-mwmc.3.10`, row `Linkshell Link List open: compass and clock hidden`. `Kuluu only`.

- Open the Linkshell item list, capture. Open Link List, capture. Open a member menu, capture. Close.
- Pass: the item list keeps the compass and clock; Link List and the member menu hide both; they return on close.
- Reference half: `artifacts/survey-b64a-w29/b2/linklist_ref.png`, `member-menu_ref.png`.

## Sheet 4: magic lists, Search area, casting pane, sound

Shared server, Surveynat (Kuluu) and Surveyref (reference) as survey w27. Surveyref can carry GM godmode; turn it off and re-zone.

### Smoke

Magic on each character: the list opens. Pass: no crash, spells draw.

### 4.1 Spells the current jobs cannot cast

`kuluu-next-zdd.29.79`, row `Magic: White Magic rows that RDM99/BLM37 cannot cast (Cure V, VI, Curaga line) draw dimmed`.
`Kuluu only`.

- `!changejob RDM 99`, set the subjob to BLM 37, zone. Magic, White Magic, both pages.
- Pass: the same rows are dim as `artifacts/survey-b64a-w27/w2z.png` and `w2_pair.png`. Then WAR 1: every row is dim.
- Matched rows at risk: `Magic: White Magic list with learned spells and help line`, the Blue Magic list rows, and Trust.

### 4.2 Set Spells: a spell already set, and an over-level spell

`kuluu-next-xfr0.12`, row `Blue Magic Set Spells editor: choosing a spell already set in another slot`. `Kuluu only`.

- `!changejob BLU 8`, no spells set. Launch with `KULUU_TRACE_OUT_IDS=0x102`. Enter Queasyshroom into slot 1 (2/10).
  Open slot 2, Enter on Queasyshroom.
- Pass: one 0x102 whose bytes match `artifacts/survey-b64a-w27/tap-already.json` (ignore sync), and focus returns to slot 2.
- Then Enter on Bad Breath (Lv.61): the list stays and no 0x102 leaves. Then remove Queasyshroom: it still removes.

### 4.3 Blue Magic title box

`kuluu-next-xfr0.13`, row `Blue Magic Options: title box with Set Spells focused`. `Kuluu only`.

- Magic, Blue Magic, Options, focus Set Spells. Pass: the title reads `Blue Magic`; the help text is unchanged.
- Reference half: `artifacts/survey-b64a-w27/f8_pair.png`.

### 4.4 Search area text size and columns

`kuluu-next-zqlo.31.173`, row `Search area list: right column text and row indent`. `Kuluu only`.
This replaces stage 39 case 4.5's Area part: stage 40 sets the labels to the shared list size (15 pt).

- Search, area list, then a zone page. Measure with `python3 scripts/ink_metrics.py`.
- Pass: cap height 0.9 to 1.1 of the reference (it was 0.87), labels indented 14, tags near x262, counts near x318, within 4 px.
- Reference half: `artifacts/implement-084c-w749/rsearcharea_ref.png`.

### 4.5 Pointer under the Casting Time pane

`kuluu-next-zqlo.31.180`. No row. `Kuluu only`; the reference was not observed.

- Open the Magic list or an auction list that the Casting Time pane covers. Start a long cast (`/ma "Teleport-Holla" <me>`,
  or any spell over 3 s). Hover and click a row under the pane.
- Pass: the row takes the hover and the click. The pane still draws. Matched rows at risk:
  `Interaction pair: Magic list opened and navigated during Casting Time (list selectable, cast completes)`.

### 4.6 Event sound state readout

`kuluu-next-dwfc.3.4`. No row. `Kuluu only`. A harness field, not a fidelity change.

- `!zone 79`, `!cs 29` with `--sound --master-volume 0.001`. Poll `{"query":"event_state"}` at 10 Hz on key-drive.
- Pass: `sound.groups.zone.ramp` runs from its value to 0 over about 1 s (30 frames).
  The event is known to leave zone 50 event 956 pinned; `!release` and leave.

## Sheet 5: bazaar

Shared server, Trialadk (Kuluu) and Trialadr (reference), Southern San d'Oria, as
`docs/delivery-bazaar-paired-observations-survey-b64a-w30-20261227.json` (on `survey-b64a-w30`).
Stage: `!setgil 100000`; both price A Egg (1488) and Cesti (16385) at 3 gil. Never confirm a purchase.

### Smoke

Commands, Bazaar, Set Prices; then Check the other character, View Wares. Pass: both open and close.

### 5.1 Card badges and lines

`kuluu-next-f6s0.28.28`, rows `Bazaar Set Prices and View Wares detail cards: Alt badge on a flag 0x0010 item` and
`Bazaar View Wares detail card: equipment type, race, level and job lines`. `Kuluu only`.

- Set Prices: focus A Egg, then Cesti. View Wares on the partner: A Egg, then Down to Cesti.
- Pass: A Egg has the Alt badge at the top right on both cards and on the Sell/Cancel card. The Cesti browse card reads
  `(Hand-to-Hand)All Races`, the DMG line and `Lv.1 WAR/MNK/RDM/THF/PLD/DRK/BST/RNG/DNC`, with no badge.
- Reference half: `artifacts/survey-b64a-w30/d3/setprices_aegg_ref.png`, `wares_aegg_ref.png`, `wares_cesti_pair.png`.
- Stage 39 case 4.3 measures the Set Prices card and price box; take both readings in one pass if sheet 4 of stage 39 is open.

### 5.2 Set Prices paging

`kuluu-next-f6s0.28.29`, row `Bazaar Set Prices list: Right and Left page the list`. `Kuluu only`.

- Hold 35 sellable rows. Right, Right, then Down nine times. Then Left.
- Pass: two pages forward, the cursor ends on row 30; Left goes back one page with the view row kept.
- The stored reference is the w30 observation text; no paging frame is stored.

### 5.3 Set Prices order

`kuluu-next-f6s0.28.30`, row `Bazaar Set Prices list: order of items gained in the session`. `Kuluu only`.

- With the client in zone: `!delitem` A Egg and Cesti from low slots, `!additem 1488`, `!additem 16385`. Open Set Prices.
- Pass: A Egg and Cesti list last, after Wolf Hide and the other rows, as in the Items menu and the Mog Safe inventory pane.
- Reference half: `artifacts/survey-b64a-w30/d3/setprices_aegg_ref.png` shows them last.

## Sheet 6: synthetic event queries

`local any lock acquire --why overlay --zones 70,235 --from trial`. Surveythrn (Kuluu); the reference is not needed.
Label each result `synthetic provider (not LSB-produced behaviour)`. Restore: none; the release drops the database.

### 6.1 Long prize rows stay inside the query frame

`kuluu-next-4x80e`, row `Event query window: a long item row stays inside the frame and clear of the scrollbar`. `Kuluu only`.

- Fixture `elite-training-bastok-markets-694-695`, zone 235, as
  [the w807 runsheet](runsheets/paired-groups-implement-084c-w807-20261227.md), sheet 6, case 6a. The actor 17740021 must be
  placed, shown and given model 82 (`docs/event-overlay-batch-observations-implement-084c-w809-20261227.json`).

```
!exec player:setLocalVar('synE',695)
!exec player:setLocalVar('synP0',1603)
```

- Talk, open the prize list. Then open a home point menu.
- Pass: every row ends inside the frame and clear of the scrollbar; coloured runs keep their colour. Title width 202 px,
  the `III x 12` row 316 px and the voucher row 247 px, each within 5 percent. The short menu keeps its placement.
- Reference half: `artifacts/implement-084c-w809/6a/p2_ref.jpg`.
- The stage 39 event cases 1.7 and 3.5 use this window too; glance that their rows still fit.

### 6.2 Race desk list ends in `Return.`

`kuluu-next-f6s0.27.8.9`, row
`Chocobo race desk item confirmation list: 'Return.' row after 'Quit.' (synthetic provider, not LSB-produced behaviour)`.
`Kuluu only`. Zone 70.

```
!pos -499.454 0 -371.542 70
!exec player:setLocalVar('synE',427)
!exec player:setLocalVar('synBal',1001)
```

- Send the `!pos` line twice, 2 s apart. Target Alangriche, Talk, main row 2 (query 8984 `We currently hold for you:`).
- Pass: the last rows are `Quit.` then `Return.`, with the cursor on `Return.`. Set the two variables back to 0.
- Reference half: `artifacts/survey-b64a-w25/A3q` and `R4`.
- Method: [the w12 runsheet](runsheets/race-garden-brenner-overlays-survey-b64a-w12-20261227.md).

## The reference was never observed: the pair must run

Run these with the sheet that stages the fixture. Observe the reference first; score or file only what it shows.

| Question | Bead | Sheet and fixture |
| --- | --- | --- |
| What the reference does after Yes on `Dispose of what is currently growing?` with a planted pot: rows removed, c2s 0x0FB count, pot and plant data, help bar, compass, Moogle line | `f6s0.24.47` | 2, after 2.4; dump first, this destroys the plant |
| Whether a seeded, a dried and a withered pot also ask the second question (Kuluu asks for every placed pot with stage not 0) | `f6s0.24.47` | 2; re-stage the pot per state |
| Cursor after No or Escape on `Make changes?` | `f6s0.24.44` | 2.2 |
| Up on the first row of the Nomad Moogle menu after the wrap change (the survey reports it; the Kuluu note says it was not observed) | `f6s0.24.43` | 2.1 |
| Layout words not swept, the short spellings `ws propose inv acmd ag rec deliverybox`, and whether silent words send a request | `1yjl.133` | 2.5 |
| Pearlsack holder rows on No.2 (To Pearl, Kick), a Pearlsack viewer, and To Pearl on No.1 for a sack member worn No.2 | `mwmc.3.9` | 3; needs a third character or a pearlsack |
| A duplicate spell into a filled slot, one over the point budget, and whether the list closes on send or on the reply | `xfr0.12` | 4.2 |
| Trust spell dimming by job | `zdd.29.79` | 4.1 |
| Set Prices paging at the first and last page | `f6s0.28.29` | 5.2 |
| Augments and remaining charges on a seller's card (`Aug`, `Alt`) | `f6s0.28.28` | 5.1; Kuluu receives no instance data |
| Hover and click under the Casting Time pane | `zqlo.31.180` | 4.5 |
| Combat idle and swing on this host (stored frames are not here) | `ptu4.14` | 1.3 |

## Stage 39 cases whose expected result changes

| Stage 39 case | Change in stage 40 |
| --- | --- |
| 4.5, Area list (`zqlo.31.173`) | Label size is now 15 pt. Pass is cap 0.9 to 1.1; do not expect the 1.2 times smaller spans. Case 4.4 here replaces it. |
| 1.7 and 3.5, NPC query windows | Query titles and rows now use the proportional list face (`4x80e`). Widths change; text and order do not. |
| 7.3 Phantom Gems title | The same face change. Judge the colour, not the old glyph widths. |

## Commits with no live case

- Test or harness only: `zdd.6` composition test, `1yjl.20` switch test, `sfv4.1` toolbar test, `f6s0.31.15` pyxis test,
  `y6e6` row keys. They need the batch gate, not a client.
- Harness with a check that any paired sheet covers: `2jj0.20` (`pair_drive preflight` reads Effects, weekday, anon),
  `f6s0.112` (bare model ids and drawn height), `i1uw` (camera loop after a zone hop).
- Records, scorecard, hub script or golden list only: `f6s0.27.54`, `.55`, `28.19`, `fk50.21`, `yxn4.141`, `f6s0.62`,
  `f6s0.67.86.10`, `f6s0.32.1.5`, `7m8.27.19`, `7m8.27.27`, `f6s0.18.117`, `kbfc3`, `17c3l`.

## Notes that disagree

- `f6s0.24.43`: the survey record says Up differs on the Moogle and the Nomad Moogle menus. The fix note says Up on the
  Nomad root was not observed.
- `f6s0.24.29`: the design gives the gardening menu state a plugin owner. The commit owns only the entry, and the note asks
  whether that meets the design. Case 2.6 does not decide it.
- `1yjl.133`: `/jump` is a run word, but the reference line recorded for it was a sitting refusal. Check the reference pose.
- `xfr0.13`: the first note names commit `b83375310`; the second says `ac4b82d52` replaces it.
- `zqlo.31.173`: the w791 note says the label size was not changed. The w817 note changes it; this file follows w817.
- `f6s0.28.29`: Kuluu pages with the Items rule. Its behaviour at the list ends is not observed for this list.
- `f6s0.24.47`: the fix treats any pot with a nonzero stage as growing. Only a planted pot was observed.
- `4x80e`: the predicted voucher row is 251.2 px against 247 px, and `II x 12` 304.5 against 310. Both are inside 5 percent.
- `f6s0.18.11.8.2.1.10`: the Bead title asks for a 2000 ms start. The recorded decision keeps 408 ms as a port addition;
  stage 40 changes only the 0x015 beside 0x016.
