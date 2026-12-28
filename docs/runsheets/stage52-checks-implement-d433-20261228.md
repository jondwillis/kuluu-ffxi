# Stage 52 on-screen checks

Author: implement-d433, 2026-12-28. Nothing here was run. The branch was uncompiled when this was written.
Build: branch `implement-d433-w333`, binary `kuluu-stage52` in the build directory of worktree implement-d433-w63.
Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.
`docs/runsheets/stage45-checks-implement-d433-w286-20261227.md`, "Before the first launch", gives the shell names and the probe, score and golden commands.
The last "Next check" note of each Bead holds the full inputs.

| L | Server | Clients | Flags | Beads |
| --- | --- | --- | --- | --- |
| 1 | local, `--why empty-zone` | Kuluu only | `--timing` | fk50.235 at zone 9 (first), fk50.236, fk50.230, picture edges |
| 2 | local, `--why inject` | pair | `--timing` | w7r7.171, w7r7.177, matched smoke rows |
| 3 | local, `--why overlay` | pair | `--timing` | dwfc.7.14, dwfc.7.17, dwfc.7.15, and dwfc.7.16 in the reference |
| 4 | shared | pair | `--timing` | f6s0.18.118, dwfc.3.18, fk50.233, fk50.235 at zone 251 |
| 5 | shared | pair | default | rvly.55, rvly.57, 56mk.24 |

## L1: regressions first

1. Pso'Xja, `!pos 123.5 16 -288 9`: the room is lit and flickers over 11.7 s. A dark room blocks the publish: 146 lights wait for the routine `lirp`.
2. Zone 18, `!pos 306 0 -2 18`, camera toward +X: light `se25` moves with a period of 16.7 s, 1.32 yalm up at 4.1 s and 3.94 on X at 8.6 s.
3. Water Spirit: at least 5 summons. The blue dome stands about 3 s after each one and stays.
4. Zone 102, `!cs 225`: no world shows at any edge before, during or after the picture. Then one event with a 0x89 id from -100 to -124.

## L2: monster skills

1. Red Lotus Blade, `!synmob 3007`, `!mobskill 34`: the core is visible at the damage number; the largest `g011` factor alpha is 0.50.
2. Final Exam, `!synmob 3110`, `!mobskill 3740`: `htz1`, `ppz1` and `ppz2` are drawn at y 30.03 in both.
3. At risk: Sacred Caper 2979, Quake 210, Dragon Breath 3438 and the three matched smoke rows. Each other sprite sheet at blend byte 0x44 is now half as opaque.

## L3: hit reactions

1. An Elvaan female WHM recasts Cure IV while a Forest Hare hits. `dfi6` plays on slot 5 at each hit during `mw00` and `mw20` in both.
2. The same with melee swings: a hit in the tail of the swing flinches in both. No flinch while mounted or defeated.
3. Guard and parry during a cast and a swing: compare with the reference. These poses can now lie over an action.
4. Skill 2893 overridden to level 1: Kuluu moves 1.40 yalm in 0.82 to 0.89 s, starting about 3 s after the skill begins. At risk: Heavy Strike 1035.
5. Reference only: one Raise III accept with `motion_trace`. Read when `std0` reaches key 50 (3.3 s or 4.4 s) and when `idl0` is requested.

## L4: events and lights

1. Zone 112, `!cs 68`, pages 1 to 5: the characters stand on the right half over plain black, with no terrain, sky or nameplate. The painting stays lit while they fade.
2. Zone 123, `!cs 105`: after `dig0` comes about 2.5 s of idle, then `rx00`, `rs00`, `rx20`. The wait agrees within 0.5 s.
3. Zone 179, `!cs 17`, about 46 Enter presses: the core rings and the fortress pods are blue.
4. `!pos 0 0 320 251`: lights `pl01` and `pl02` pulse with a period of 2.0 s.

## L5: menus

1. Zone 230 with all 134 `map_of` key items, Map > Change Map: after West Aht Urhgan [3] comes The Adoulin Islands [4]. The list ends Abyssea [9], East Ulbuka Territory [15], Ra'Kaznar [5], Escha [2], Far East [1].
   Then a character with partial ownership: the list is unchanged from the matched row.
2. Map side menu: leave it on Change Map, then `/map`. Repeat on Wide Scan and after a zone change. After a relog the cursor is on Markers.
3. Sales Status with no listings: one empty item square and no text in the card. With one listing: unchanged. Record what an empty slot below a listing shows in the reference.
