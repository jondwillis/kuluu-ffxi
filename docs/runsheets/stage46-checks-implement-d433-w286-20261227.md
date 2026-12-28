# Stage 46 on-screen checks

Author: implement-d433-w286, 2026-12-27. Nothing here was run.
Build: branch `implement-d433-w276` (tip ce7a70ef6), which contains stage 45. Reference: pin 4cb22de1, baseline, 1280x720.
Run `docs/runsheets/stage45-checks-implement-d433-w286-20261227.md` first, or on this build.
Its "Before the first launch" section gives `KD`, `AS`, `$BIN`, the script, probe and score commands, and the golden rule.
Here `OUT` is `artifacts/<actor>/s46`, scripts have prefix `stage46-`, and frames on "MacBook" are not on the Mac mini.

## Launches

| L | Server | Clients | Flags | Order | Time |
| --- | --- | --- | --- | --- | --- |
| 1 | shared | Kuluu only, leased GM character | default 15 FPS | 78, 256, 258, 234, primer (any), trade help (235), claim (any) | 30 min |
| 2 | local `--why overlay` (all zones lazy) | Kuluu only, plus `headless_partner.py` | default | lobby first; 230; 106; 100 | 45 min |
| 3 | same slot as L2 | pair, LIVE reference | `--timing`; reference `--silent-audio`, `FFXI_SOUND_LOG=1`; Kuluu `--sound --master-volume 0.001` | 230, 231, 100, 33, synmob | 60 min |
| 4 | same slot | pair, LIVE reference | Kuluu `--fps-cap 20`; reference `--fps-divisor 3` | one wall run | 10 min |

L3 is optional per check: drop a block rather than add a launch.

## L1: shared server, Kuluu only

### ujbtu and dwfc.27 camera
- Inputs: script `camera`, then `cam KD` at each stop. Repeat the two 256 headings 3 times.
- Expect ujbtu: eye (485.95,-227.24,-20), forward +x, yaw -1.571 (mod 2 pi). Then `{"camera":{"yaw":1.5707963,"pitch":0.0}}` reads back 1.571 with eye x 486.05.
- Expect dwfc.27: heading 0 eye x -84.2 looking east; heading 128 eye x -83.8 looking west; eye 1.14 over the feet; within 0.3 yalm and 5 degrees.
- Stored: `artifacts/implement-d433-w270/78/z78b_ref.png` (78). The 256 frames are on the MacBook (`artifacts/survey-b64a-w42`); numbers above.
- Rows: ujbtu has none (record on the Bead). `render` "Western Adoulin coalition hall at (-84, 18) beside the east wall: camera seat and look direction after a placement"

### rvly.47 compass NPC dots (stage 46 range and blend)
- Inputs: `!pos 4 -1 -20 234`, Map open and close, capture. `!pos -18 -3 -52 234`, capture.
- Expect: pose 1 shows Gray Wolf and Gelzerio (23.4 yalm, faint: strength 0.42) only; pose 2 has 3 dots. NPC add at full strength (0,77,24).
- Stored: `artifacts/implement-d433-w259/compass/p1_ref.png`; height sweep `d2.5_ref.png`, `d3.5_ref.png`, `d4_ref.png` in that folder (drawn to 3.5, none at 4).
- Rows: the three `hud` rows named in the stage 45 rvly.47 block, plus `hud` "Compass NPC dot at 23 yalm".
- Golden at risk: `compass-vertical`.

### zdd.155 and zdd.157 primer page
- Inputs: script `primer`; then the pad lines in its last note.
- Expect: PageUp zooms in to 4x fit (5120 px), PageDown to fit (1280); about 1x a second; zoom stays across pages and reopen. Pan 450-480 px/s, clamps flush.
  Page change resets pan to the default corner (777,567 of 2560). Left stick pans, right stick vertical zooms, character stays (speed 0).
  Offsets +-20 px, speed +-15%. Blank paper (125,121,103) within 10% per channel; the chat log draws over the page.
- Note: Kuluu opens at 1x by design (view (0,284)); the reference opens at 2x. The default is an open question, not a failure.
- Stored: numbers in the w272 JSON (frames on the MacBook).
- Rows: `help-desk` "Adventuring Primer page view: page scale and framing" (record, keep its reason class); "Adventuring Primer page view: page brightness"; "Adventuring Primer page view: movement keys pan the page and the character stays"
- At risk: golden `menu-nov-hd-primer-w439`; `help-desk` "Help Desk: Adventuring Primer browser"; the map window brightness (open Map once).

### fkzw9 item help lines
- Inputs: `!additem 1449`, target a standing NPC, Trade, place the whiteshell, open its help.
- Expect: authored line 4 `294. The engraving commemorates the` stays on one row; no extra row. Record: `docs/curator-costume-rename-paired-observations-survey-b64a-w77-20261227.json`.
- Row: `items` "Item help for Tukuku whiteshell: authored line breaks in the trade window"
- At risk: `items` "Augment line text on the description page 2"; "Weapon description card for a long item-level weapon: level/jobs line and <Item Level:N>".

### i8s67 claim cut
- Inputs: with "Vanquish Multiple Enemies I" taken: `!exec player:setEminenceProgress(12,200,200)`; Quests, Records of Eminence, Current, Enter on the row.
  Start `capture_keydrive.py --port KD --out OUT/claim --burst --fps 30 --seconds 3`, then Enter on Yes.
- Expect: no intermediate detail-window frame; only the `Receive rewards?` prompt shrinks, about 0.17 s.
- Row: `quests-roe` "Records of Eminence: claim Yes closes the detail over the list with no detail close effect"
- At risk: `quests-roe` "Records of Eminence: claim a completable objective through its confirmation prompt (c2s 0x10E)".

### Also look in L1
- fk50.221 changed file: `!pos -267 -5 -380 258` from 234, eye within 0.2 of (-270,-5.94,-380).
- Golden `camera-seat-room-arrival-w192` at a Mog House entry: `golden camera-seat-room-arrival-w192 --require-match`.

## L2: local slot, Kuluu only

### q1jfv registered notice (before world entry)
- Inputs: lobby, Create Character, one character per nation, Register Yes; capture the notice.
- Expect: the chosen nation's city and crest stay behind the notice and the progress line.
- Stored: `artifacts/implement-084c-w336/registered_ref.png`.
- Rows: `lobby` "Create Character: scene behind the 'Player data registered.' notice is the chosen nation's city with its crest"; "Create Character: the nation scene stays behind the 'Player data registered.' notice"

### f6s0.28.34 to .38 Delivery Box (Mog House)
- Inputs: two parcels to an offline character. Stage one: open the list on an empty slot, close it. OK to send. Enter on the sent slot, Escape, Enter, Enter (cancels). Take it back.
- Expect .36: label `Recipient` with the list open, `(preparing)` on the staged slot when closed. .38: the list cursor row stays white.
- Expect .37: sent icon at half brightness. .34: help title `Cancel Delivery`, red Cancel replaces OK, second Enter cancels, Escape returns. .35: field empty, label `Recipient`.
- Stored: `artifacts/implement-0e8f-w93/dbox_sent_ref.png`, `dbox_staged_ref.png`, `dbox_list_ref.png`. The button look (`survey-b64a-w90/delivery/e8_side.png`) is on the MacBook.
- Rows (`delivery`): "Delivery send: sent-slot help title, red Cancel button and two-step cancel"; "Delivery send: Recipient field after a cancelled parcel is taken back"; "Delivery send: Recipient label while the item list is open with parcels staged"; "Delivery send: sent parcel slot icon dimming"; "Delivery send: text colour of the item list's cursor row"
- At risk: `delivery` "Delivery send window: staged slot cells with count, focused OK and Cancel".
- .38 shared colour, one cursor row each on the way past (white; disabled stays dim): auction `artifacts/implement-d433-w221/c4_left.png`, blacklist `artifacts/implement-ad37-w55/04-one-entry.png`,
  shop `artifacts/implement-084c-w749/rshopbuy_ref.png`, concierge `artifacts/implement-b978-w39/concierge/reference-row-cursor.png`.

### f6s0.27.107 bodyless model (230)
- Inputs: the w77 0x00E look injection on Apairemant (model 46) and Phamelise (48), control 2361 (`synthetic_provider.py local N render`, `--set 50:u16=<model>`).
- Expect: 46 and 48 draw no body and no nameplate; 2361 draws. Frames are on the MacBook; score from the w77 record.
- The w281 crossed-actor run on kuluu-next-f6s0.27.108 can change this rule. Run it here if a reference is up.
- Row: `npc` "Look update from an equipped NPC to standard model 46 or 48, which holds no drawable actor (synthetic provider (not LSB-produced behaviour))"

### wsj6g mob dots (106)
- Inputs: `!changejob NIN 99`, `!zone 106`, Map open and close, `!spawnmob 17211416`, script `mobdots`.
- Expect additive over the background: strength 0.82 (23), 0.63 (26), 0.37 (30), 0.12 (34), none at 35.5 and 38; full add (255,56,49).
  Pass: opacity against the stored peak within 0.1 (reference 1.0, 0.74, 0.53, 0.13).
- Stored: `artifacts/implement-d433-w263/ng23_ref.png`, `ng26_ref.png`, `ng30_ref.png`, `ng34_ref.png`. Peaks: (255,104,100), (203,70,72), (165,85,87), (86,51,58).
- Row: `hud` "Compass monster dot as NIN: fade with distance"

### rvly.53 and rvly.54 party dot and heights (100)
- Inputs: partner `!zone 100`, invite; Kuluu `/join`; an outsider PC beside (second headless partner). Partner at dy +3, -3, +6, -6 by `!pos`.
- Expect: party add (96,42,86), PC (0,28,92), so party minus PC about (+92,+16,0) +-25. Half alpha at 3, no dot at 6, above and below.
- Stored: none for heights. This checks the static rule only; rvly.54 scores in L3.
- Rows: no party-colour row (record on the Bead, or `--add` in `hud`).

### fk50.228 own monster lines (100)
- Inputs: `!monstrosity` (Rabbit), `!exec player:delStatusEffect(xi.effect.GESTATION)`, `/monsterskill "Foot Kick" <t>` on a mob.
- Expect: `Rabbit readies Foot Kick.` and `Rabbit's gestation effect wears off.` (w89 record). Read the `uses` line; it needs L3.
- Row: none. Record on the Bead.

### Compass matched rows at risk (L2, stage 45 code and 8d1a31b1d)
- `hud`: "Compass dots for nearby mobs and players"; "Compass PC and NPC dot tint"; "Compass dot range cutoff (about 22 yalm)" (now expected to differ: 28.8); "Compass dot fade from 16 yalm to the cutoff"; "Compass mob dot colour"
- `hud`: "Compass dot of an NPC 3 yalm above or below the player"; the three targeted-dot tint rows; the pet dot row; both NIN rows ("drawn up to 36 yalms", "shown only after the Map closes")
- `map`: "Compass radar shows a same-party member dot and recolours it after leaving"; "Compass radar draws allied-party member dots in the same tint as own-party dots"
- Golden `compass-range-fade-nsandoria` records a 22 yalm cutoff and checks position only; do not read its pass as a dot match.

## L3: pair with a LIVE reference

| Bead | Why live | Inputs | Expect on both | Row |
| --- | --- | --- | --- | --- |
| yxn4.147 | no stored fade series | walk the 230 to 231 zone line; burst both | first light to 97% in 0.9-1.0 s | `zone` census "Ordinary zone line and Mog House entry: time from s2c 0x00B to the next s2c 0x00A and black-screen length" |
| zm81.27.1 | no stored resume reading | 230 or 100: 20 s of track, engage, disengage | resumes at the saved position, full level | `audio` census "Music level and position when the zone track returns after battle: ramp and restart versus continue" |
| 0x8c.9.1 | added names not recorded for these cases | open Items; view one auction category unscrolled; get an item token; reopen | same added names | `chat` census "Auto-Translate Items category after an auction category view, a treasure-pool drop, a received item token and a logout to relogin: listed names, order, duplicates and lifetime" |
| zdd.153 | predicted values only | cases S2, C2, B1, S1 of `docs/runsheets/charge-time-reductions-survey-b64a-w51.md` | per charge 33, 50, 20, 48 s, within 1 s | `jobs` "Scholar stratagems with the job point charge-time gift: Charge and Next rows (SCH99, 0x119 Calc2)"; "Corsair Quick Draw with Quick Draw Recast merits: Charge and Next rows (COR75, 0x119 Calc2)"; "Beastmaster Ready with Sic Recast merits: Charge and Next rows (BST75, 0x119 Calc2)" |
| w7r7.171 | frames on the MacBook (`artifacts/survey-b64a-w87/signature/hum.png`) | `!synmob` 3007, `!mobskill 34` | columns, blade flames, ring, trail | `world-render` "Monster family hum (model 3007): signature mob skill red_lotus_blade (skill 34): ready clip, skill clip, effect and combat line (Cirdas Caverns synmob stand-in, synthetic provider, not LSB-produced behaviour)" |
| fk50.227 | never observed | `!pos 152.1 -0.2 -12.9 231`, Vana 21:50; walk an actor across an area | light eases (0.4 per frame); lamps kept | `world-render` census "Point lights applied to one actor model and one zone chunk beside two lamps at night" |
| rvly.54 | acceptance is paired | slope in 100: partner and pet 3 and 6 yalms above and below | half alpha at 3, none at 6 | none; record on the Bead |
| fk50.228 | `uses` line never observed | as L2 | same `uses` line | none |
| dwfc.5.63 | effect witness | `!zone 33`, spec/on00 disks | disks at height 0 | `world-render` census "Effect after routine command 0x9C or 0x9D on an actor that turns or animates" (not scored by the disks) |

`synmob` restarts the map once: seed it before the clients log in (`local N synmob --zone 100 --model 3007`).

Matched rows at risk in L3:
- fk50.227 lamps: `world-render` "Scene light at 06:00 Vana: actor light steps within 1 s in the reference, eases over about 10 s in Kuluu (Selbina)"; "Scene light at 06:00 Vana re-trial: Selbina actor light steps by about 30 percent within 1.4 s in the reference, eases in Kuluu (weather 1, 40 s)"
- fk50.227 lamps: `world-render` "Night gate tunnel lamps: glow size, lamp glass and wall light pool"; `transport` "Silver Sea ferry cabin: lamp-lit interior lighting and shadow"
- zm81.27.1: `audio` "Solo battle music switch timing: engage, defeat and disengage".
- yxn4.147: `mog-house` "Zone arrival fade-in: brightness curve over the fade"; "Zone line: black hold shows no lit frame before the fade-in"; `zone` "Zone arrival: self fade-in and staged NPC arrival".

## L4: 0cy.30.1 low frame rate

- Why live: paired step lengths. Run a slanted wall for 5 s from one `!pos` on both, `waypoint_walk.py` or numpad8 hold.
- Expect: one terrain update per frame; end point and yalm per second agree. Above 50 ms frames stay open.
- Row: `movement` census "Held run under a low and uneven frame rate on open ground and along one wall: distance per second, per-update step length and end point against the same run at the normal rate"

## Cannot run yet

| Check | Missing |
| --- | --- |
| dwfc.5.63 scoring | no identified effect that runs 0x9D on an actor that turns |
| Delivery Cancel button look (f6s0.28.34) | `artifacts/survey-b64a-w90/delivery/`, MacBook only |
| w7r7.171 without a reference | `artifacts/survey-b64a-w87/`, MacBook only |
| f6s0.27.107 final rule | the crossed-actor run on kuluu-next-f6s0.27.108 |
| zdd.155 default zoom | a user decision (1x now, reference 2x) |

w7r7.173 is documentation only.
