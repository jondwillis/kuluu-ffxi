# Re-trial runsheets for landed Beads (survey-0a90-w11, 2026-12-04)

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

## What the "160" count is

`python3 scripts/parity_scorecard.py --check-census --summary` prints "landed awaiting a Kuluu check".
The number counts Beads, not rows. `landed_queue()` in `scripts/parity_scorecard.py` selects them:

- The Bead is `open` or `in_progress` and is not an epic.
- A commit from the last 30 days names it in the subject, and that commit changes more than scorecard files.
- Its scorecard rows are listed as `rows N`. Rows that are `different` or `missing` with that `bead` field count. Settled and `excluded` rows do not.

The queue holds 161 Beads at this writing.
Only 56 of them own unsettled rows, 165 rows in total.
The other 105 Beads own no unsettled row. They are listed in the appendix and need no re-trial runsheet.
The separate "re-trial queue" (rows whose Bead is closed) is 0.

## Result of the evidence check

Every one of the 165 rows cites a paired observation that was recorded before its landing commit,
or a re-trial of an older build that still showed a difference.
Those captures record the difference the Bead fixed. They do not cover the landed behavior.
Rows scored from existing evidence: 0. Each row needs a new Kuluu capture on a build that contains the landing commit.
The reference half can reuse the cited reference observation when its pin (4cb22de) and game (30261102_0) match.
The runsheets say where that is enough.

Rows whose cited evidence is a Kuluu-versus-reference run after the landing but that still differ:
`kuluu-next-vxne.4`, `kuluu-next-vxne.6`, `kuluu-next-zm81.6` (w35 re-trial, 2026-12-02) and `kuluu-next-0cy.9`
(`docs/landed-checks-0cy9-zdd3217-paired-observations-20261202.json`, oblique wall slide still rests at the free heading).
Their Beads must stay open or get a follow-up. They are not re-trial candidates until a new fix lands.
`kuluu-next-dwfc.5.5` row: the 2026-12-04 w2 census records that Kuluu keeps its element count past far, so the landed kill-flag rule does not show in that capture either.

## Shared setup (all groups)

Take these steps before any runsheet. The skills hold the full rules: `.agents/skills/bead-cycle/SKILL.md` and `.agents/skills/verify/SKILL.md`.

1. `python3 scripts/hub_push.py --sync`, then `python3 scripts/cargo.py build` for the Kuluu binary (`target/debug/kuluu`). Record `git rev-parse HEAD` and the binary SHA-256. Confirm the landing commit is an ancestor of HEAD.
2. Reference: `reference/xi-on-anything` pin 4cb22de, game 30261102_0, baseline profile. Launch both with `scripts/run-client.py` and `scripts/run-reference.py` (`--menu-profile baseline`, Reference Minimum, 30 FPS).
3. `python3 scripts/host_capacity.py reserve --actor <actor> --pair`. Exit 75 means queue. Release at the end.
4. `python3 scripts/lease.py acquire retrial:<family>` for the family you score. Read the family shard in `docs/parity-scorecard/<family>.json` again before scoring.
5. Local server (lock work): `python3 scripts/synthetic_provider.py local any lock acquire`; free it with `local N lock release`. Check `host_capacity.py check` before staging.
   Rows marked "synthetic provider" in the scorecard need this. Client-local rows need only `xi-trial` (shared) or no server.
6. Drive and capture both clients with `scripts/pair_drive.py`. Scratch goes to `build/<actor>/`. Write the evidence record to `docs/<topic>-paired-observations-<date>.json`.
7. Score with `scripts/scorecard_store.py`, one row at a time, only on a paired result. A row that still differs gets its reason updated and the Bead reopened or a follow-up filed.

Column key in each table: Server = `local` needs a lock-bundle server (lock work), `xi-trial` is the shared server, `none` is client-local.

---

## R1 chat-log: Log Window, channels, emotes (family chat, communication, slash-commands)

Lease `retrial:chat` and `retrial:communication`. Fixture: `xi-trial` pair with two characters per side for observer rows.
Kuluu needs the `Trialgk`-style performer and observer characters named in the cited records.

| Bead | Rows | Server | Fixture / zone | Ordered inputs | Expected (closing acceptance) |
|---|---|---|---|---|---|
| kuluu-next-0v2r | 9 chat | xi-trial | xi-trial pair, zone 230 (South San d'Oria), Window 1 and 2 logs with scrollback lines | F; Enter; Page Up/Down; numpad +; Enter on a player line; Escape | F shows title, help line, row count. Enter opens the full-screen tab strip. Tabs filter by channel. Escape steps back. Link menu lists Tell, Request, Cancel Request, Copy. Resize-time row keeps the slow default. |
| kuluu-next-1yjl.13 | 10 (communication 9, slash-commands 1) | xi-trial (two chars); Tarutaru look row needs `local` DB edit | Bastok Mines (234), performer and observer pairs per `docs/aim-observer-*` | `/point` facing eight directions; `/wave <t>`; `/aim` unarmed and with bow and ammo; bare `/jobemote`; observer views from a perpendicular heading | `/point` prints the direction word; targeted form names the target and the performer turns. `/aim` without a ranged weapon prints 'Failed to execute command.' for sender and observer; `/jobemote` bare prints the command error. Observer refusal depends only on the performer's gear. Tarutaru look draws as Tarutaru on its own client. |
| kuluu-next-1yjl.35 | 2 chat (missing) | xi-trial | Two eligible characters | `/assistj`, `/assiste`, `/aj`, `/ae` from a muted and an unmuted sender | Muted sender lines still echo and deliver. Aliases send and echo like the long forms. Reference half exists in `docs/two-client-social-assist-reference-receiver-20261202.json`. |
| kuluu-next-kg6z | 1 chat (missing) | none | Any zone, inventory and an AH category viewed first | Open Auto-Translate picker, Items category | Recently seen items list in name order. Reference half in `docs/auto-translate-items-research-20261202.md`. |

## R2 config: chat filters, effects, graphics, party icon (family config)

Lease `retrial:config`. Fixture: `xi-trial` pair, West Ronfaure (100) for graphics, a fight against a monster for filters.
The filter rows need an observed second player fight for rows 36-41. The reference build for foes rows is the patched `xi-ref-chatwin` 813fd32 on pin 4cb22de.

| Bead | Rows | Server | Zone / pose | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-fljh | 6 | xi-trial | Fight zone, two characters | Config > Chat Filters toggles per row (own hits and misses ON; special rows 13, 36-41; foes rows 32-35), then fight | Rows ON hide own lines while monster lines stay. Row 36 hides another player's starts-casting line. OFF restores. |
| kuluu-next-1yjl.20 | 3 | xi-trial | Zone 230 | Party Attacks ON with a partner; `/clock`; examine from another char; Log Window 1 Basic OFF | Partner hits hidden; mode 208 routes to Window 2 and follows the Emotes row; `/clock` mode 140 line hidden. |
| kuluu-next-1yjl.76 | 1 | xi-trial | Fight with a mob skill | Foes row 36 OFF, observe readies line | mode 110 foe readies line hidden. |
| kuluu-next-vxne.4 | 1 | xi-trial | Fight zone | Config > Effects: All effects ON, You to monster ON while engaged | Reference removes the target effect. Last result differed (vxne.4.4): needs a new fix before re-trial. |
| kuluu-next-vxne.6 | 1 | xi-trial | West Ronfaure tree sightline | Clipping Plane max/min/mid/max; Character Models Displayed 25, 37, 50 | Far trees removed per the reference curve (gone from about 12). Last result differed (no consumer): hold until a fix lands. |
| kuluu-next-vxne.20 | 1 | xi-trial | Party with an other-party alliance member nearby | Party Icon Display ON, OFF, ON | No lower-left member panel for a held alliance member. |

## R3 events and dialog text (families npc, activities, chat, content)

Most rows are `synthetic provider (not LSB-produced behaviour)`, so they need a local server with the overlay events.
Lease `retrial:npc` and `retrial:activities`. Launch both clients from the same fixture and run the injected event on each.

| Bead | Rows | Server | Fixture | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-yxn4.56 | 5 | local | Synthetic overlay: Michaela event 405, Mog Garden furrow, grove and vein refusals, Erudite Moogle (synT presets) | Run each preset with item id 0 | Item placeholder id 0 renders empty. Not '.', not 'Purchase 0 ?' per the reference text. |
| kuluu-next-yxn4.73 | 3 | local for 2 rows; East Ronfaure (101) client-local for Smilebringer 11011 | Smilebringer 11011; Brenner zone text 7472 | Talk to the NPC; capture the line | 7F 93 consumes two bytes. Empty string keeps the following comma. A string argument substitutes. Brenner line shows the capturer's name. |
| kuluu-next-yxn4.77 | 5 | local (zones 110, 182, 230, 80) and Uleguerand Range ENM | Injected zone dialog 12275, 7283, 10020, 12964 | Trigger the dialog | Date and time codes 7F A4-A8, AB, AC print the reference fields. Zero value renders as in the reference. |
| kuluu-next-0kt5 | 1 npc | local | Gobbie Mystrix, talk preset 7 (event 4002), inventory full | Talk | 'You cannot obtain the .' and the second line indented two cells. |
| kuluu-next-f6s0.27.70.5 | 1 chat | local | sparkle fixture of w54, fp_cat menu closed | Inject basic message 828 | Reference text unobservable (crash row). Score only after a reference render exists; else keep different. |
| kuluu-next-f6s0.18.60 | 1 npc | none (GM) | Bastok Mines 234 | `!exec player:startEvent(1)`, no input | Nine unboxed left-aligned narration lines. |
| kuluu-next-yxn4.89 | 1 npc | local | Archanne preset 2, event 10007 | Choose the memory recall row | Screen fades to black and stays black; the event ends. |
| kuluu-next-f6s0.27.17.4 | 1 npc | local | Dremi eligible query, after earlier 9700 runs in one session | Run 9700 events in order, open the query | Eight rows, area-blessing row absent (work table persists). |
| kuluu-next-f6s0.27.19.1 | 1 activities | local | Michaela, gold then mythril cup | Trade the gold cup, then the mythril cup | Second Trade shows event 405 engraving text with the cup name. |
| kuluu-next-f6s0.27.58 | 1 content (missing) | local | Maze Mongers fixture `maze-0x0ad-vouchers-runes`, event 20001 | Inject 0x0AD, run `maze-picker-chatnachoq-20030` | Order prompt rows, emphasis, help lines match. |
| kuluu-next-f6s0.24.15.1 | 1 activities | local | Mog Garden furrow event 1012 (lock bundle 43ya) | Start the furrow event | Plants and baskets hidden from the first line until zone reload (confirm the stay-hidden half on the fixture). |

## R4 instance content and Vana'Bout (families content, quests-roe, party)

Lease `retrial:content`. Local server required (synthetic provider). Existing runsheets: `docs/instance-content-residual-runsheet-survey-a0a0-w49-20261204.md` and `docs/instance-content-sparkle-msg828-runsheet-survey-a0a0-w54-20261204.md`. Use them for the fixture details.

| Bead | Rows | Server | Fixture | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-f6s0.27.22.2 | 1 | local | A.M.A.N. Trove win, Terminal Coffer open | Win, open the coffer, capture the visible log window | Clear-time and record lines at modes 151/190, not say. The visible reference window is not yet captured: collect it first. |
| kuluu-next-f6s0.27.73 | 1 | local | Salvage instance | Twelve cell uses, then the first floor 1 to 2 transfer | Kuluu prints no extra 'The device doesn't respond...' line. Order-specific repro in the Bead. |
| kuluu-next-f6s0.21.4 | 2 | local | Vana'Bout 0x110/0x111 injects | Status page 2 > Quests; remove objective with full Yes hold | Quests window shows Current, Completed and the record. Remove sends c2s 0x10D and the list rebuilds. |
| kuluu-next-0x8c.4 | 1 content | xi-trial (solo forced time-up) | Battlefield with timer, PUP99 Activate for the recast variant | Time-up, or Activate during recast | 'Time left: 0:00:30' style text in the reference; Kuluu prints the duration. Hour and minute boundaries. Needs a common time anchor. |
| kuluu-next-f6s0.51.1 | 1 party | xi-trial | Leader with an alter ego out | Invite a player | Refusal line 'You are not authorized to perform...' and no invite packet reaches the target. |

## R5 fishing (family craft, slash-commands)

Lease `retrial:craft`. Server: `xi-trial`, Selbina bank (zone 248), fishing rod and bait. The hook timer row needs an injected 0x037, so that row needs `local`.

| Bead | Rows | Server | Pose | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-f6s0.29.3 | 7 | xi-trial | Selbina positions of `docs/selbina-fishing-location-observations-20261120.json` | `/fish` at each pose; away from water; with and without rod and bait | Location refusal 'You cannot fish here.' pink, mode 123, before rod or bait refusals. No wait panel. Gauge and cue match. |
| kuluu-next-dwfc.2.5 | 5 | xi-trial, races Tarutaru, Elvaan, Mithra, Galka plus the default | Selbina bank | Cast, let the line break (status 60) | Kuluu warning within 0.3 s of the reference and release within 0.5 s of 5.3 s. |
| kuluu-next-dwfc.2.3 | 1 | local | Selbina bank, injected 0x037 status 56 with timer 300 | Inject | Hook wait rearms to about 300 s. |

## R6 targeting, nameplate and 0x00E model (families hud, nameplate, world-render)

Local server (synthetic provider) with lock bundle `ak76`. Existing runsheet: `docs/gap-731-header-icon-runsheet-20261203.md` (T1-T11).
Lease `retrial:nameplate`, `retrial:hud`, `retrial:world-render`.

| Bead | Rows | Server | Fixture | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-bobe | 5 | local (BallistaInfo) and xi-trial (T4, T5, T6, T8-T10) | Runsheet T1-T11 | Per the runsheet | Header icon precedence matches. Mentor beats new adventurer. Away beats others. GM glyph by level. Conflict icon for BallistaInfo 0-7. |
| kuluu-next-5hv6 | 1 hud | local | Self target, new-adventurer flag set false and true | Target self | Own name blue in every state. |
| kuluu-next-n2df.19 | 7 nameplate | local | Injected s2c 0x00E variants V1-V6, D16, D22 on actor 2712 (w10, w21, w48 files) | Inject each variant, capture label | Names resolve by rules A-F: 'NPC' base, 0x35 rename, ActIndex 0x500 ignored, position-only update reverts. |
| kuluu-next-fk50.113 | 1 | local | Model 2712 to 1534 and back | Inject SendFlg 0x01 | Old model held 0.4-1.0 s, absent 0.4-1.0 s with label hidden, new model fades in with shimmer. |
| kuluu-next-fk50.46.3 | 5 | local | Sparkle models 2422, 2423, 2424; Temenos marker 2423 to 1336 | Inject, status 3 and 7, SendFlg 0x20 | Colours amber, green, blue; hidden at status 3 and 7; removed on despawn; in-place model change swaps. |

## R7 input, camera, movement (families input, config, movement)

Lease `retrial:input`. Pointer and gamepad rows are client-local. A physical pad is needed for the live rumble rows (virtual gamepad `xi-ref-vpad` covers the rest).

| Bead | Rows | Server | Fixture | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-lg9.18 | 10 | none | Baseline 30 FPS, outdoor zone with an NPC, Commands menu, lobby screens | Pointer over ground, NPC, menu row; key press; motion; Scroll Lock; drags; window focus loss; Items row drag | Arrow over world, ring over actors and UI. Hidden after keys, shown on motion. Glides to the menu row. Tinted arrow in drags. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`. |
| kuluu-next-lg9.5 | 5 (config 1, input 4) | none | Virtual gamepad pair | Right stick 0.25, 0.30, diagonal, above dead zone; camera keys held with stick | Dead zone matches; linear turn rate with no renormalization; axis Normal/Inverted signs match. |
| kuluu-next-6fme.1 | 4 | none (physical pad for the live rows) | Pad, Effects Screen shaking OFF/ON | Level 4/10/256 outputs; chat call tags (`<call>`, `<ncallN>`); force feedback OFF | Motor 0/1560/40000; call pulse train 2 s; shaking filter stops rumble; FF off stops all calls. |
| kuluu-next-dwfc.7.1 | 1 movement | xi-trial | Locked-on target, analog stick | Travel at 30, 60, 120, 150 degrees | Same mvl/mvr/mvb onset angles within tolerance. |
| kuluu-next-0cy.9 | 1 movement | xi-trial | Port San d'Oria (232) wall, start x 17.12 height 0 z -142 (heading 215) | Hold forward 4 s into the oblique wall, five runs | Heading holds the slid value (reference rests at -49.5). Last check differed: hold until a fix lands. |
| kuluu-next-9wsn | 1 world-render | local (`!pos -290 102 380 106`) | North Gustaberg 106, kt river line | Idle 30 s, then one walk step | Player holds y 102 within 0.1 and the camera matches the reference within 0.2 yalm. |

## R8 map, menus, transport (families map, menus, menus-level-2, transport, content, slash-commands)

Lease `retrial:map`. The region-map rows need data packets (0x071) so use `local`.

| Bead | Rows | Server | Fixture | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-zdd.23.13 | 10 | local (0x071 shim) plus xi-trial for cold request | Outdoors, no party or linkshell | Commands > Region Info > Besieged, Campaign, Colonization; `/bmap`, `/cmap`, `/colmap`, long forms | Pages show their markers and labels, centred as in the reference. Received values replace pending labels. Cold Besieged sends one 0x05A. Colonization shows Coalition Rank and Bayld. |
| kuluu-next-rvly.34 | 5 | xi-trial three characters (alliance) | Allied party | Open Full Map; enter Markers; peer moves, leaves, zones | No ally marker until Markers is entered. Position held at open. Reopen shows the new position. |
| kuluu-next-f6s0.30.1 | 5 | xi-trial | Zones 223 (airship) and 220 (Selbina ferry), Manaclipper | Board, open map, observe arrival camera | Route chart, hidden compass, position '(?-?)', arrival camera. Existing runsheet: `docs/airship-residual-runsheet-survey-a0a0-w40-20261204.md`. |
| kuluu-next-vtci | 6 (session, root-menu, mog-house) | xi-trial | Zone 230 and Mog House | Root menu Log Out and Shut Down; `/logout` engaged and idle | Yes/No prompt default No. Log Out confirm. No chat countdown in the Mog House. Shut Down countdown with the menu open. |
| kuluu-next-i0cp | 4 delivery | xi-trial | Delivery box, items Seal of Genbu, 'A' Egg, Wing Egg, Bonbori, augmented Bronze Cap | Open the send list for a cross-account recipient | Alt, NODELIVERY and augmented non-Ex items grey. Ex-only white. |

## R9 effects, particles and sky (family world-render)

Lease `retrial:world-render`. Most rows need 30 fps window capture of both clients (`capture_windows.py`) and the census tools `scripts/reference_particle_census.py`. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.

| Bead | Rows | Server | Fixture | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-dwfc.4.4 | 3 | xi-trial | Cure cast (kr10); La Theine wata spray | Cast Cure; stand at the pond | Bubble path under 0x29-0x2B sine; two wata generator nodes of 16 particles each. |
| kuluu-next-dwfc.4.13 | 4 combat | local (COR, BRD, Hot Shot) | Bard song, Light Shot while engaged, Hot Shot | Run each action, capture weapons | Instrument shown during song; weapons hidden during Light Shot and Hot Shot; gun appears about 0.5 s later. |
| kuluu-next-dwfc.5.5 | 1 | xi-trial | Silver Knife sd03 lamps | Move beyond far and return | Live count drops (77 to 32) within 0.3 s, restarts on return. Last Kuluu census showed no kill. Hold until a fix lands. |
| kuluu-next-dwfc.5.9 | 2 | xi-trial | West Ronfaure (100) `!pos 147 -49.7 116`, Shisai Kaboku; title loop | Use the item; wait three title cycles | Item sequence per routine; title clip start-to-start durations match. |
| kuluu-next-dwfc.5.19 | 1 | local | COR 99, `!exec player:addLearnedAbility(98..114)` | `/ja "Ninja Roll"` | About 7 s of six rotating cards, numeral, aura. |
| kuluu-next-dwfc.8.6 | 3 | xi-trial | West Ronfaure sky; Selbina; La Theine G11 | Stationary camera, 30 fps, phase correlation at 4 s and 40 s | Normalized correlation and flow rate within tolerance of the reference. |
| kuluu-next-f6s0.61 | 1 | xi-trial | Valkurm Dunes shore, stationary camera | Capture 10 s | Surf and beach edge move. |
| kuluu-next-fk50.15.3 | 1 | xi-trial | Reisenjima river pose rp01 | Stationary frames | Water surface colour matches. |

## R10 audio (family audio)

Lease `retrial:audio`. Silent audio logs on both clients. Observations exist in `docs/zm81.6-paired-audio-observations-20261201.json`.

| Bead | Rows | Server | Fixture | Ordered inputs | Expected |
|---|---|---|---|---|---|
| kuluu-next-zm81.6 | 1 | xi-trial | Fixed listener pose, slider top and 0.63 | Level up | se012094 then se000007 once each, centre pan, gain within 1 dB of the reference. Last result differed: hold until gain is fixed. |
| kuluu-next-zm81.33 | 1 | local (lock hold, zone 48, `music-0x05f-day-142`) | Al Zahbi | Inject day music 142 | Track 142 and 178 play audibly. |
| kuluu-next-zm81.14 | 1 | local | Leased furnished house, Symphonic Curator | Open the song list, page Next | Rows per window and paging match. |

---

## Counts

| Group | Beads with rows | Rows | Local server | Client-local / xi-trial |
|---|---|---|---|---|
| R1 chat-log and emotes | 4 | 22 | 0 (one DB edit row) | 22 |
| R2 config | 6 | 13 | 0 | 13 |
| R3 events and dialog | 11 | 21 | 19 | 2 |
| R4 instance content | 5 | 6 | 5 | 1 |
| R5 fishing | 3 | 13 | 1 | 12 |
| R6 targeting and 0x00E | 5 | 19 | 18 | 1 |
| R7 input, camera, movement | 6 | 22 | 1 | 21 |
| R8 map, menus, session | 5 | 30 | 10 | 20 |
| R9 effects and sky | 8 | 16 | 5 | 11 |
| R10 audio | 3 | 3 | 2 | 1 |
| Total | 56 | 165 | | |

Rows scored from existing evidence: 0.

Held until a fix lands (the last landed check still differed): kuluu-next-vxne.4, kuluu-next-vxne.6, kuluu-next-zm81.6, kuluu-next-0cy.9, kuluu-next-dwfc.5.5.

## Appendix: landed Beads with no unsettled row

These 105 Beads are cited by recent commits and own no unsettled scorecard row. They need no re-trial. Close them when their acceptance holds, or leave them while their work continues.

kuluu-next-0cy.13, 0x8c.9, 2xn8, 3dac, 43ya, 4kep, 4y3c, 558, 7m8.9, 7m8.9.17, 8nbt, 9n67, agai, ak76, bauw, bxoa, ctw2.3, dqg, dwfc.2, dwfc.2.2, dwfc.2.9, dwfc.3, dwfc.4.15, dwfc.5, dwfc.5.10, dwfc.5.2, dwfc.5.8, dwfc.7, dwfc.7.7, dwfc.7.8, dwfc.8.1, dwfc.8.10, e4n2, f6s0.18.11.8.2.1, f6s0.18.11.8.5, f6s0.18.54, f6s0.19, f6s0.20, f6s0.21.4.2, f6s0.24, f6s0.24.10, f6s0.24.11.1, f6s0.24.15, f6s0.24.21, f6s0.24.8, f6s0.27, f6s0.27.10, f6s0.27.17.2, f6s0.27.19.2, f6s0.27.2, f6s0.27.22, f6s0.27.41.1, f6s0.27.51, f6s0.27.59, f6s0.27.6, f6s0.27.61.1, f6s0.27.69.2, f6s0.27.9, f6s0.28, f6s0.28.14.1, f6s0.28.17.1, f6s0.28.18, f6s0.29.4, f6s0.30.5, f6s0.30.6, f6s0.30.6.1, f6s0.32, f6s0.32.1.2, f6s0.32.13, f6s0.32.15, f6s0.32.3.3, f6s0.32.5, f6s0.51, fk50.15.1, fk50.46, fk50.68, gqop, ktv1, lg9.18.10, nokr, obdg.2, osxd, p4j0, q8gx, rvly.5, sgqb, t9qt.12, ucg3.19, vufv, vw15, vxne.15, vxne.33, vxne.48, vxne.6.5, vxne.9.4, w7m7, w7r7, wn9a, x9pd, xjqd, yxn4.79, yzry, zdd.32.17, zm81, zm81.23.

(All ids carry the `kuluu-next-` prefix.)
