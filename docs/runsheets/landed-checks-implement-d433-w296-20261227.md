# Landed checks: runsheet for Beads with a fix on the hub

Author: implement-d433-w296, 2026-12-27. Nothing here was run or built. Build: one `kuluu` of hub main 01ae03404 or later.
Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720. Host: Mac mini. Most MacBook frames are not on it.

Scope: 95 Beads from the landed list, less survey-b64a and jw holders and the eight the coordinator handles.
A (tests) 5, B (Kuluu only) 45, C (live, quiet, host, hardware, user) 36, D (not landed or already met) 9.

Row counts are unmatched rows of the listed Beads, without settled intentional rows. An unverified or follow-on row can need more than the step gives.

## Common rules

- Setup, `PD`, leases, launch and cleanup lines: stage 39 runsheets, "Common setup" (`docs/stage39-runsheets-implement-084c-w805-20261227.md`).
  "stage39 case N" and "case N" after "stage40" (`docs/stage40-runsheets-implement-084c-w805-20261227.md`) give the full steps. The table gives the pass values.
- Trial driving rules apply: GM `!` lines through `PD chat`, 115 bytes or less, 2 s apart; walk with numpad8/2/4/6; zone after `!changejob`.
- Golden: `python3 scripts/pair_drive.py --key-drive K --agent AS --side kuluu golden <name> --require-match`.
- Never Yes to a bid, purchase, sale or Remove All. Restore fixtures. Never `!setweather`, `!addtime` or `masterJob` on shared.
- Score: `python3 scripts/scorecard_store.py set "<row>" --family <f> --status matched --bead <id> --evidence <path> --identity <commit>`.
  A frame "not on host" means: score only what the stated number or text decides; otherwise keep the row and record why.

## A. Tests decide

The stage `cargo.py test` over all workspace libs covers these. Install-gated tests must print real data, not SKIP (`FFXI_DAT_PATH`).

| Bead | Filter (`python3 scripts/cargo.py test ...`) | Note | Rows |
| --- | --- | --- | --- |
| f6s0.24.45 | `-p kuluu-session --lib house_remodel_request_matches_the_observed_bytes` | codec bytes pinned | 1 |
| f6s0.31.15 | `-p kuluu-render-actors --lib installed_riftworn_pyxis_969_draws_no_static_flare_quad` | install-gated | 0 |
| fk50.169 | `-p ffxi-dat --lib retail_4_bit_ji_image_decodes_from_file_271` | install-gated; visual rows are a separate survey gap | 0 |
| 7m8.27.18 | `-p kuluu --lib the_progress_line_sits_in_the_lobby_panel_over_the_scene` | reference fill already recorded | 0 |
| 2jj0.36 | `-p kuluu --lib results_follow_their_files_and_captures_keep_their_order` | B1 glance optional | 0 |

Rows of f6s0.24.45: `mog-house` "Mog House Remodel: c2s 0x0CB Param1". Score it from the test: the row is the c2s value.

## D. Not landed, or acceptance already met

| Bead | Why |
| --- | --- |
| wws.35 | Met: both release rows matched on 30935b64b (commit 3b0faf383, `docs/solo-combat-paired-observations-survey-b64a-w35-20261227.json`). |
| sfv4.1 | Met: `MenuHelpBarPlugin` already owned the toolbar; 3bd234f6b adds only the test `the_help_toolbar_comes_only_from_its_plugin`. No production change to compare before and after. |
| dwfc.5.2 | Met by static read (`docs/skirt-motion-tables-static-read-implement-084c-w826-20261227.json`): selector sources, counts, verdict, unresolved items recorded. A paired waist-type check is a follow-up, not acceptance. |
| f6s0.30.27 | Met: consumer named (rider turn), 0 yalm effect, Kuluu applies it since c5966bd2c (`docs/mount-rider-turn-static-read-implement-084c-w825-20261227.json`). The turn side is read in B6 as an extra. |
| dwfc.9 | Not a landed fix: a citation audit. Acceptance still needs matched checks for unmatched contracts. |
| 1yjl.20 | Not all landed: only the consumer test (f73c977a0) is new; several options stay unobserved or untrialled. |
| zdd.20 | Only the dialogue branch is fixed (cc9b7f795; checked in B3 step 6). Other macro branches stay open. |
| f6s0.103 | Partial: packet count is matched; page write times, name limit, Escape, error and header rows were never observed. |
| dwfc.3.11 | Not all landed: the 0x98, 0xC1, 0x7E case 2, 0x71 0x53 and 0xB4 0x15 holds stay open (w696 note). |

## B. Kuluu-only launches

Order: most rows first. "Rows" counts unmatched scorecard rows owned by the launch Beads.

| Launch | What | Beads | Rows | Client min |
| --- | --- | --- | --- | --- |
| B1 | Shared, Kuluu only: list windows and query windows | 7 | 11 | 50 |
| B2 | Shared, two Kuluu clients: Link List and bazaar (230) | 5 | 9 | 45 |
| B3 | Shared, Kuluu only: jobs, macros, chat | 8 | 8 | 45 |
| B4 | Local `--why restart --zones 100,102,173` (stage39 sheet 2 hold): mounts, targeting, remote movement | 5 | 7 | 45 |
| B5 | Shared, Kuluu only: Mog House | 6 | 5 | 35 |
| B6 | Local `--why overlay` (also stage46 L2 / stage47 L1): synthetic cases | 5 | 5 | 50 |
| B7 | Shared, Kuluu only: world, camera, map, sound log | 10 | 3 | 50 |

Minutes are estimates; none was timed. Run in the order of this table.

### B1: Shared, Kuluu only: list windows and query windows

Characters: Surveysixn (one GM character). Zone order: 230, 231, then 234.

| Bead | Steps | Pass | Evidence |
| --- | --- | --- | --- |
| zqlo.31.176 | stage39 case 4.6: Key Items categories, Emote List | bead x16, label x31; face x11, label x30; each within 2 px | `artifacts/implement-084c-w749/rkeycat_ref.png`, `remote_ref.png`, `rkeyitems_ref.png` |
| zqlo.31.178 | case 4.6: Currencies 1 and 2, Help Desk root and a sub-page, RoE Objective List | Currencies bead x59..67, label 74 (frame not on host); Help Desk bead x28..35, label 45; bead on RoE category rows, state orbs stay | `artifacts/implement-084c-w749/rhelp_ref.png`, `artifacts/implement-084c-w302/item4_eminence/objective_page_next.png` |
| zqlo.31.179 | case 4.6: Quests root; Config Gameplay, Global, Gamepad | bead at Current, Completed, RoE; bead before each Config heading, labels unmoved (Config frame not on host) | `artifacts/implement-084c-w302/item4_eminence/quests_root.png` |
| zqlo.31.173 | stage40 case 4.4: Search area list and a zone page, `ink_metrics.py` | cap 0.9 to 1.1 of reference; indent 14, tags x262, counts x318, within 4 px | `artifacts/implement-084c-w749/rsearcharea_ref.png` |
| zqlo.31.180 | stage40 case 4.5: open a list the Casting Time pane covers, cast, hover and click under it | the row takes hover and click; the pane draws | no reference; no row |
| y8lyn | 231: `!pos -183.75 11 252 231`, Ramua 17723430, synthesis information, Recruit | whole question with `?` inside the window; a short query is 366 wide | reference frame not on host; the pass is binary |
| zdd.23.10 | 234: Region Info, Conquest; hold numpad6, 2, 4, 8 12 s each | cursor clamps x 100..1130, y 104..430 of 1280x720; sheet covers the window at each end | numbers in `docs/survey-b64a-w1-gaps-paired-observations-survey-b64a-w1-20261226.json` (conquest_pan) |

Rows:
- zqlo.31.176: `ui` "Key Items and Emote List: icon at the row start"
- zqlo.31.178: `ui` "Currencies list: bead mark at the row start"; `ui` "Help Desk menu: bead mark at the row start"; `ui` "Records of Eminence Objective List: bead mark on category rows"
- zqlo.31.179: `ui` "Quest log root: bead mark at the row start"; `ui` "Config pages: bead mark before each section heading"
- zqlo.31.173: `ui` "Search area list: right column text and row indent"
- y8lyn: `craft` "Event query window: a prompt wider than every row is drawn whole (Ramua recipe advice)"; `npc` "Event query window with a prompt wider than its rows shows the whole prompt (guild recipe list)"
- zdd.23.10: `hud` "Region Info Conquest map: cursor clamps where the map starts scrolling (left, right, upper, lower)"; `hud` "Region Info Conquest map: the scroll stops with the sheet covering the window"

### B2: Shared, two Kuluu clients: Link List and bazaar (230)

Characters: Shadenative (shell owner) and Shadecheck, both Kuluu, `chars.gmlevel` checked before login; `!additem 1488` A Egg and `!additem 16385` Cesti; `!setgil 100000`. Zone order: Link List first, then bazaar; no zoning.

| Bead | Steps | Pass | Evidence |
| --- | --- | --- | --- |
| mwmc.3.9 | stage40 case 3.1 (four shell/pearl slot combinations); add a Pearlsack viewer on No.2 if the fixture has a sack; `KULUU_TRACE_OUT_IDS=0x071,0x077` | Tell/To Sack/Kick: No.2 on No.2 on/dim/dim; No.1 on No.1 on/on/on; No.1 member No.2 on/dim/on; pearlsack viewer No.2 dim Kick row; Enter on dim sends nothing | stored frames not on host; rule in `docs/linkshell-party-paired-observations-survey-b64a-w29-20261227.json`. The To Pearl row stays unverified without a third character |
| mwmc.3.10 | case 3.2: item list, Link List, member menu, close | item list keeps compass and clock; Link List and member menu hide both | same record |
| f6s0.28.28 | case 5.1: Set Prices focus A Egg, Cesti; Check the seller, View Wares (never buy) | A Egg Alt badge on both cards; Cesti browse card `(Hand-to-Hand)All Races`, DMG line, `Lv.1 WAR/MNK/RDM/THF/PLD/DRK/BST/RNG/DNC`, no badge | text rule; w30 frames not on host |
| f6s0.28.29 | case 5.2: hold 35 sellable rows; Right, Right, Down x9, Left | two pages forward, cursor ends on row 30; Left one page back, view row kept | w30 observation text |
| f6s0.28.30 | case 5.3: `!delitem` A Egg and Cesti from low slots, `!additem 1488`, `!additem 16385` | both list last, as in Items and Mog Safe panes | w30 observation text |

Rows:
- mwmc.3.9: `communication` "Link List member menu on a No.2 list viewed by the shell holder: dim To Sack and Kick rows"; `communication` "Link List To Sack on a No.1 list for a member whose pearl is in No.2"; `communication` "Link List member menu on a No.2 list viewed by a Pearlsack holder: Tell and a dim Kick row"; `communication` "Link List member menu on a No.2 list for a Pearlsack holder seen by the shell holder: dim To Pearl and Kick"
- mwmc.3.10: `communication` "Linkshell Link List open: compass and clock hidden"
- f6s0.28.28: `bazaar` "Bazaar Set Prices and View Wares detail cards: Alt badge on a flag 0x0010 item"; `bazaar` "Bazaar View Wares detail card: equipment type, race, level and job lines"
- f6s0.28.29: `bazaar` "Bazaar Set Prices list: Right and Left page the list"
- f6s0.28.30: `bazaar` "Bazaar Set Prices list: order of items gained in the session"

### B3: Shared, Kuluu only: jobs, macros, chat

Characters: Surveynat (one GM caster). Zone order: 230 first, then job changes (zone after each), 231 not needed.

| Bead | Steps | Pass | Evidence |
| --- | --- | --- | --- |
| f6s0.27.99 | 230: stage39 case 3.4 (Ailevia 615 with four `older row` lines); capture 9, 19, 29, 40 s | about 8, 6, 4, 2 lines; the waiting message stays; count holds at the menu | `docs/event-message-log-idle-hide-observations-implement-084c-w789-20261227.json` |
| zdd.20.6 | case 3.3: macro `/echo s1`, `/target <st>`, `/echo s2`; run with Enter, then Escape. Make the macros in Edit Macros: the w768 fixture is not on this host | `s2` only after Enter; never after Escape | recorded reference rule |
| zdd.20.7 | case 3.3: open Ctrl1, Enter on Next twice, Escape; then golden `menu-nov-l2-macros-edit-w439` at the grid | grid cursor on Ctrl3 | golden |
| xfr0.13 | `!changejob BLU 8`, zone; stage40 case 4.3 | title box `Blue Magic`, help unchanged | record text (w27 frame not on host) |
| xfr0.12 | case 4.2 with `KULUU_TRACE_OUT_IDS=0x102` | one 0x102 with spells[1]=0x57 for slot 2 and focus returns; Bad Breath sends nothing | `docs/open-world-paired-observations-survey-b64a-w27-20261227.json` |
| zdd.29.79 | `!changejob RDM 99`, sub BLM 37, zone; case 4.1; then WAR 1; also open Trust on WAR with learned Trusts | Cure V, VI, Curaga to V dim; WAR 1 all dim; learned Trusts not dim | same record (w2z frame not on host) |
| zdd.20 | same macro fixture: Ctrl+2 (three `/echo` with waits), then `!cs 862`, move the dialogue cursor | A1, A2, A3 print at their waits. Bead stays open | reference rule |
| f6s0.18.11.8.2.1.10 | `RUST_LOG=info,map_packet=trace`; `!cs 862` (stage40 case 1.7) | every datagram with 0x016 also carries 0x015 (if no 0x016 is sent, record it and do not score) | `docs/periodic-send-interval-rule-reference-research-implement-d433-w210-20261227.json` |

Rows:
- f6s0.27.99: `npc` "Event dialogue message window: earlier event lines after a query answer or a new event (synthetic provider)"
- zdd.20.6: `macros` "Macro execution: a sub-target line holds the later lines, which run after the pick is confirmed and not after a cancel"
- zdd.20.7: `macros` "Edit Macros grid: the cursor follows the button stepped to with Prev and Next in the edit window"
- xfr0.13: `jobs` "Blue Magic Options: title box with Set Spells focused"
- xfr0.12: `jobs` "Blue Magic Set Spells editor: choosing a spell already set in another slot"
- zdd.29.79: `menus-level-2` "Magic: White Magic rows that RDM99/BLM37 cannot cast (Cure V, VI, Curaga line) draw dimmed"
- zdd.20: `macros` "Macro running when an event dialogue opens: its later lines still run at their waits"
- f6s0.18.11.8.2.1.10: `movement` "0x015 beside the event participant request 0x016 while an event loads its actors"

### B4: Local `--why restart --zones 100,102,173` (stage39 sheet 2 hold): mounts, targeting, remote movement

Characters: Trialdk (Kuluu, Galka M), headless Trialfk; `synmob --zone 100 --model 376` before login. Zone order: 102, 100, 173.

| Bead | Steps | Pass | Evidence |
| --- | --- | --- | --- |
| wg4z6 | stage39 case 2.9 at 102 `setPos(-559,0,680,192,102)`, focal 350, `!mount 0` | own chocobo: head top y130, name row about 36, each within 4 px; mount size 0.9 to 1.1; Hume M variant name rows 62..71, head 131..132 | numbers only; w786 and w761 frames not on host |
| mthoy | same capture as wg4z6; remote view from a second Kuluu or relaunch order swapped | head and shoulders at the numbers above; remote name rows within 2 px | numbers only |
| q1fov | case 2.9: `/dismount`, `!mount 2` | head top y198, name row 119, within 4 px | numbers only |
| f6s0.67.86.10 | 100: case 2.8 on foot, headless partner jumps 11, 11.8, 12.2, 13.5, 20 yalm; `motion_trace.py` | 11 and 11.8 move about 4 frames with `run0`; 12.2 and more placed at once with `idl0` | `docs/relayed-runner-clips-and-warp-paired-implement-084c-w776-20261226.json` |
| hzud1 | 173: case 2.5, `/attack <st>` with no target and with partner targeted | cursor opens on self, or on the partner; Enter attacks; Escape sends nothing | reference frames not on host; rule is binary. Arrow colour threshold stays for C1 |

Rows:
- wg4z6: `world-render` "Chocobo mount size under a Galka rider (own and remote)"; `nameplate` "Chocobo rider nameplate height, remote and own, at a matched camera"
- mthoy: `nameplate` "Chocobo rider seat height on the chocobo (local and remote)"
- q1fov: `world-render` "Raptor rider seat height, Galka rider (own)"; `nameplate` "Own nameplate height on a Raptor, Galka rider"
- f6s0.67.86.10: `movement` "Remote player whose position report lies more than 12 yalms away is placed there with the idle clip"
- hzud1: `targeting` "/attack <st> while not engaged opens the sub-target cursor"

### B5: Shared, Kuluu only: Mog House

Characters: Surveyfoun, fixture from stage40 sheet 2 (`chars.moghouse`, pot planted); dump first. Zone order: one Mog House; `/logout` last.

| Bead | Steps | Pass | Evidence |
| --- | --- | --- | --- |
| f6s0.24.43 | stage40 case 2.1 | Up on Storage selects Remodel; Down on Remodel selects Storage; NPC lists clamp | record text |
| f6s0.24.44 | case 2.2 | reopen: cursor on No changes | record text |
| f6s0.24.46 | case 2.3, `KULUU_TRACE_OUT_IDS=0x0CB`; restore the style | no Help window during `Make changes?`; payload `05 01 68 02` | record text |
| f6s0.24.47 | case 2.4: Remove All, answer No and Escape only. Never Yes | question shown, No selected; No leaves pot and plant, no 0x0FB. Scores the first row only; the Yes row is C1 | `docs/mog-house-joblist-paired-observations-survey-b64a-w28-20261227.json` |
| f6s0.24.29 | cases 2.6 and 2.7 (chooser, flowerpot, `/garden`, `/layout` after relog) | chooser opens both ways; Examine line and camera unchanged | no row change; matched rows at risk |
| 1yjl.133 | case 2.5: Layout view, one `pair_drive.py chat` line per word | run, refuse with the changing-layout line, `here`, command error, or silence, per the Bead description and w95 groups | `docs/layout-typed-commands-paired-observations-survey-b64a-w95-20261227.json` (w28/w95 jsonl not on host) |

Rows:
- f6s0.24.43: `mog-house` "Mog House Moogle menu: Up on the first row wraps to the last row"
- f6s0.24.44: `mog-house` "Mog House Remodel list: cursor on reopen"
- f6s0.24.46: `mog-house` "Mog House Remodel: Help window while Make changes? is open"
- f6s0.24.47: `mog-house` "Mog House Remove All with a growing plant asks before disposing of it"
- 1yjl.133: `slash-commands` "Layout view typed commands outside the gated set: reference runs, refuses, errors or ignores them"

### B6: Local `--why overlay` (also stage46 L2 / stage47 L1): synthetic cases

Characters: Surveythrn (Kuluu only); label results synthetic provider. Zone order: 230 (.70.9 in the Mog House, `chars.moghouse=charid` offline; .113 outside), 231, 70, then any zone for dwfc.4.2.

| Bead | Steps | Pass | Evidence |
| --- | --- | --- | --- |
| f6s0.27.70.9 | case A2 of `docs/packet-inject-batch2-paired-observations-survey-b64a-w8-20261226.json`: level 99, key items 3361 and 3375, inject `trust-ascension-points-0x08e`, then 0x061 job byte 23 (`runsheets/packet-inject-batch2-survey-b64a-w6-20261226.md` section A) | columns dim, no NEXT cost, Enter prints `That command cannot be used outside of your Mog House.`, no dialog | record text (w8 frames not on host) |
| f6s0.113 | outside the Mog House: render `master-levels-0x01b-probe --set 104:u32=0 --name ml-flags0` and `--set 104:u32=0x0040001e --name ml-flags1`; inject `master-level-unlocked-0x061.bin`, then each; open Status, Master Levels; also inject with the window open (section M of `runsheets/packet-inject-batch2-survey-b64a-w6-20261226.md`) | two columns `Warrior 10, Monk 20 / White Mage 0, Black Mage 50 / Rune Fencer 1`, current job yellow; flags 0 empty body | case M text in the w8 record (frames not on host) |
| f6s0.27.100 | 231: `runsheet-scripts/npc-event-overlays-E-phantom-gems-survey-b64a-w3.jsonl`, fixture `phantom-gems-box-trisvain-3002`, to the confirmation | title key item name in the same blue-violet as unselected rows; rest body colour | colour stated in the Bead (w15 frame not on host) |
| f6s0.27.8.9 | 70: stage40 case 6.2 | last rows `Quit.` then `Return.`, cursor on `Return.` | w25 record text |
| dwfc.4.2 | gap-effects runsheet I1: render 0x00E spawn and 0x038 in one datagram; send 0x038 again after 5 s. No registry fixture yet: render with `synthetic_provider.py render` | first never plays; second plays. `motion_trace.py` | `docs/routine-start-unready-actor-static-read-implement-084c-w826-20261227.json`; no row |

Rows:
- f6s0.27.70.9: `status` "Status > Trust Ascension > Alter Ego Points as a monipulator inside the Mog House: rows view-only and Enter refuses (synthetic provider, not LSB-produced behaviour)"
- f6s0.113: `status` "Status > Master Levels window rows from s2c 0x01B job mastery flags and levels (synthetic provider, not LSB-produced behaviour)"
- f6s0.27.100: `content` "Phantom gems Box event 3002: key item name colour in the confirmation title (synthetic provider, not LSB-produced behaviour)"; `content` "Event query title: a key item name draws in the key item colour (Phantom Gems confirmation, synthetic provider)"
- f6s0.27.8.9: `activities` "Chocobo race desk item confirmation list: 'Return.' row after 'Quit.' (synthetic provider, not LSB-produced behaviour)"

### B7: Shared, Kuluu only: world, camera, map, sound log

Characters: one GM character; `--sound --master-volume 0.001`, `RUST_LOG=info,audio=info`. Zone order: 234, 230, 231, 288, 107/235/196.

| Bead | Steps | Pass | Evidence |
| --- | --- | --- | --- |
| 7m8.43 | stage40 case 1.4; goldens `menu-nov-root-map-w426`, `menu-nov-l2-map-top-w439`, `region-map-cursor-keys-player-still` with `--require-match` | zoom and pan while held; player does not walk; goldens pass | goldens |
| 2kgx | case 1.5: `!zone 230`, `!cs 862`, hover and click rows (needs window focus) | hover moves the cursor; one click confirms once | no row |
| 7m8.17 | stage39 case 4.10 goldens `camera-yaw-pos-bastok-mines-wall-w43`, `camera-yaw-pos-open-230-w348`, `camera-seat-mog-door-exit-8mtd7` | all pass; no snap on first person, orbit, event | goldens |
| xwgdy | stage39 case 4.8 under `lease.py acquire zone:230`; send `hideName(false)` before release | Ephauge name hides and returns; cursor tip about 14 px over the head | w778 frame not on host |
| 6456g | 231: stage39 case 4.9, `model_draws` query after 30 s | 17725440, 17725441, 17725449 submitted and trees visible | record `docs/holiday-tree-draw-paired-implement-084c-w776-20261226.json` (w776 frames not on host) |
| 7m8.22 | town, field, cave and one zone change from the above | sky, fog, sun, ambient present and unchanged by eye; no leftover weather. Coordinator judges: no before build here | no row |
| zm81.45 | `!exec player:changeMusic(0,143)` with `FFXI_PERF_TRACE=1` | log `bgm 143 started (5852160 frames ... loop_frame=Some(140028)`; no frame over 100 ms | no row |
| ewrp | `!zone 102`, get aggroed | red line runs from player to mob | no row |
| dwfc.5.61 | 288: `!pos -494.02 -0.34 136.41 288` once; wait 30 s; Talk Grimslight | own height -0.08 to -0.11 held; Talk works | w23 case X1 number |
| zdd.32.26 | `!mount 0`, F1, Enter at `!pos 557.5 0 -317.1 107`, `!pos 0 0 0 235`, `!pos 45 0 -340 196` | Dig listed only in 107 (with Chat, Dismount) | `docs/chocobo-dig-row-static-read-implement-084c-w825-20261227.json`; no row |

Rows:
- xwgdy: `nameplate` "NPC name hidden by name_vis bit 0x08 (GM hideName)"
- 6456g: `world-render` "Northern San d'Oria holiday trees: every tree in view is drawn, near and beyond 35 yalms"
- dwfc.5.61: `movement` "Server position change into a narrow cleft (!pos, Escha - Zi'Tah): the own actor keeps the server height"

## C. Quiet host, Kuluu only

Hold `host_capacity.py quiet`. Reference numbers are stored. Run the B4-slot items before B4 ends if the host is quiet.

| Bead | Steps | Pass | Where |
| --- | --- | --- | --- |
| f6s0.67.86.7 | stage39 case 2.2: five `/attack <t>`, `map_packet=trace` | 0x037 to `ink0` median 0.56 to 0.68 s | B4 slot |
| y2h02 | case 2.7 (RNG 75, gun) | one `gu1?` loop 1.29 to 1.58 s | B4 slot |
| umu25 | Sleepga, two hares and an immune Orcish Fodder (`!exec addImmunity`), 25 fps or more | popup 3.08 to 3.28 s after the finish 0x028; row already matched on presence | B4 slot |
| f6s0.29.27 | `motion_trace.py` on 17723429 (231), 28 fps or more | g100 starts with no hold after g110 (about 4.57 s) | any shared |
| f6s0.27.23.20 | fence burst at the w589 pose, x=732 pillar | glow20 range and period 0.9 to 1.1 of 27.25 px (22..28.5) and 1.06 s; w493 script not on host, measure with numbers on the Bead | own hold |
| f6s0.67.98 | zone 82 `!cs 214`, 30 FPS `--timing` | no frame over 100 ms at SceneMapLoad or Restore | own hold |
| 2jj0.35 | screenshots against sham queries with `FFXI_PERF_TRACE=1` (w720 script not on host) | no added frame over 50 ms; two bursts keep counts | any |
| 2jj0.22 | `capture_keydrive.py --burst --fps 30 --seconds 5`, window covered, then screen locked (user locks it) | 150 distinct non-black frames, mean 15 fps or more | needs the user for the lock |

- f6s0.67.86.7: `combat` "Delay from a command to the own character's engage and cast clip"
- y2h02: `combat` "Ranged attack with a gun: loop period of the aim hold clip gu10"
- f6s0.27.23.20: `status` "Objective area fence: the outer glow of the light pillars pulses"
- f6s0.67.98: `performance` "Event scene-map load and restore frame stall: zone 82 event 214"

## C. Live reference launches

### C1: Live reference pair, shared (60 min): 9 Beads, 7 rows

| Bead | Inputs | Expect on both |
| --- | --- | --- |
| 2jj0.20 | `pair_drive.py preflight --match-focal` once, first step | weekday, anon, Effects print (reference weekday and anon stay unavailable: record why) |
| 1yjl.132 | stage39 case 2.6 | Right shows Call for Help; record Left, second Right, list after Enter |
| f6s0.116 | case 2.11 (`/sitchair`, Galka) | name height within 0.1 yalm |
| f6s0.115 | case 2.10 (mount 29, 37, 1, 3; Hume or Elvaan F) | name height within 0.1 yalm; also the turn side of mount 3 |
| ptu4.14 | stage40 case 1.3 unarmed idle, swing, disengage | same `btl0/1`, `at00/10`; no row |
| haqjw | own Drain on a mob, Cure on a second PC, counter and retaliation, 28 fps | fill, trail, height; number within 0.1 s |
| lzfe9 | Combo and an area skill with an additional effect on two mobs, 25 fps | stages at 0.7; effect on each mob |
| hzud1 | partner at 20 to 29 and 50.5 yalm, `/attack <st>` | arrow colour threshold (acceptance part) |
| f6s0.24.47 | Mog House, after B5: reference answers Yes (destroys the plant; dump first) | Yes row: rows removed and 0x0FB |

Rows:
- 1yjl.132: `menus-level-2` "Right on Disengage in the engaged Commands list shows Call for Help"
- f6s0.116: `nameplate` "Chair sitter: nameplate height above the standing anchor, scaled by the rider's size"
- haqjw: `combat` "Combat popup of a counter and a retaliation: number over the struck attacker"; `combat` "Combat popup of a drain and of recovery on the player: fill, trail colour and rest height"
- lzfe9: `effects` "Multi-hit weapon skill on one target: effect routine runs at 0.7 of the authored delays"; `effects` "Area weapon skill with an additional effect: the effect plays on each target it hits"
- f6s0.24.47: `mog-house` "Mog House Remove All: Yes at Dispose of what is currently growing? removes the pot and keeps the other furnishings"

### C2: Live reference pair, shared (45 min): 7 Beads, 5 rows

| Bead | Inputs | Expect on both |
| --- | --- | --- |
| fk50.211 | `!pos -80 0 -480.1 100`, summon Leviathan, same pose | upper-left box 0.9 to 1.1 of 238,239,238 (box position needs the reference; w735 frames not on host) |
| fk50.212 | `!pos -97.134 24.25 -105.979 151`, routine `eva1` on 17396183 | soft flame, no square edge |
| 67jg | Selbina dock clear to rain (local `--why weather`, quiet) | sun fade row; fog and star curves |
| l05qz | find an off-sheet position, read both clock labels | same label |
| f6s0.18.11.8.2.1.10 | only if B3 saw no 0x016 | packet traces on both |
| 7m8.27.1.9 | lobby creation, other races at equal movie times | pose and camera within 0.9 |
| 7m8.27.1.8 | one posed skeleton joint reading at a known movie time (Hume M joints 3, 80, 88) | within 1 percent of body height |

Rows:
- fk50.211: `world-render` "Leviathan arrival swirl bands (mesh hyun): brightness and opacity of the near bands"
- fk50.212: `world-render` "Castle Oztroja Torch Stand fire (routine eva1): flame and glow shape"
- 67jg: `world-render` "Sun fade after a weather change to rain (Selbina dock, 16:09 clear to rain, matched camera pitch 0.056)"
- l05qz: `map` "Grid cell label for a position off the map sheet"
- 7m8.27.1.9: `lobby` "Create Character: per-stage model pose and camera"

### C3: Live reference pair, local `--why overlay` / `inject` slot (50 min; fits stage46 L3): 7 Beads, 4 rows

| Bead | Inputs | Expect on both |
| --- | --- | --- |
| f6s0.27.8.8 | zone 70 event 427 options 6 and 7, first and later card page; also one rental scene | chocobo drawn, framing 0.9 (w25 frames not on host) |
| f6s0.27.2.40 | case B Ballista menu with `reference_packet_tap` for Quarry and `/quarry` | same rows and c2s bytes |
| f6s0.27.70.10 | fp_cat and fp_cat2 | title, help line, header, boxes, submenu (w8 frames not on host) |
| w97nj | Port Bastok `setPos(53.2,8.5,-222.8,128)`, `synS` 4, Ancestry Moogle Exit | own model swap time within 10 percent |
| dwfc.4.25 | ROM/104/4.DAT `ef_1/1081/g006` death frame | burst colour and orientation at death |
| dwfc.4.27 | a 0x44 effect, per-frame child count after parent death | within 2 frames |
| 229m9 | `reference_particle_census.py --volume`, zone 102 `!pos -681 -22.59 2`, 00:00 and 12:00 (`--why time`) | gain within 10 percent |

Rows:
- f6s0.27.8.8: `activities` "Chocobo race desk card scene: chocobo and event camera on the card pages (confirmation and paddock entry) (synthetic provider, not LSB-produced behaviour)"
- f6s0.27.2.40: `instances` "Ballista self action menu: Quarry with Scout (PetraCount 3) or Sprint (PetraCount 0) in place of Trade under allegiance 3 (synthetic provider, not LSB-produced behaviour)"
- f6s0.27.70.10: `status` "Alter Ego Points windows: title, help-bar line, points header, balance and description boxes, submenu (synthetic provider, not LSB-produced behaviour)"
- w97nj: `lobby` "Ancestry Moogle exit: own model keeps the previewed appearance briefly after the fade in"

## C. Other host, hardware or user

| Bead | Needs |
| --- | --- |
| f6s0.27.23.13 | quiet host, pair, `motion_trace.py` on a remote monipulator (row unverified) |
| 7m8.16 | user display: fullscreen reload needs a real mode switch under `focus_cue.py hold` |
| kva4.11 | Steam Deck: pad-only Game Mode login |
| kva4.13 | user: HorizonXI login from macOS (footer check is possible without it) |
| kva4.18 | Steam Deck: AppImage log folder |
| kva4.19 | Steam Deck (or macOS change-trace build) frame measurement |
| kva4.8 | Steam Deck: floor AppImage, shortcut, grip keys (user) |
| zl4cv | `--release` and docker builds, then the Deck footer |

Rows: f6s0.27.23.13: `content` "Monstrosity: walking motion of another player's monipulator"

## Fit into the existing sheets

- Stage 45 was run by implement-d433-w290 (`docs/stage45-checks-implement-d433-w290-20261227.json`). Do not plan on its launches.
- Stage 46 L1 (shared, Kuluu only, 30 min): add B7 steps `xwgdy`, `zm81.45` and `6456g` (231); or B1 `zqlo.31.180`. Its character must be GM.
- Stage 46 L2 and stage 47 L1 (local `--why overlay`, Kuluu plus headless partner): add all of B6 (zones 230, 231, 70). `f6s0.67.86.10` also fits: partner and zone 100 are there.
- Stage 46 L3 (live pair on that slot): add C3 (`f6s0.27.8.8`, `.27.70.10`, `.27.2.40`, `w97nj`); add `ptu4.14` in zone 100.
- Stage 47 L1 zone 102 step: add `ewrp` and `zdd.32.26` zone 107. Zone 231 step: add `f6s0.29.27` if the host is quiet.
- Stage 47 L2 (weather pair, live): add `67jg` (Selbina) and `229m9` only if `--why time` is also held.
