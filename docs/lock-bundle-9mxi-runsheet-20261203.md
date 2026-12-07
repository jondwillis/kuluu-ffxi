# Lock hold run sheet: event-overlay NPC batch (bundle kuluu-next-9mxi)

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-5ef9-w28, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to
`docs/lock-bundle-9mxi-paired-observations-<date>.json` and comment on each member Bead below.
Format follows the [2xn8 run sheet](lock-bundle-2xn8-runsheet-20261203.md) and the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md). Its section 4 GM lines and section 5 zone blocks B1 to B14 are the first plan for most rows here. This sheet replaces them for bundle `kuluu-next-9mxi`.
Lock bundle: `kuluu-next-9mxi`. It has no children. Its members are the 35 Beads it tracks (`bd dep list kuluu-next-9mxi`).
Earlier holds: eight paired-observation files `docs/9mxi-lock-bundle-paired-observations-*.json` (2026-12-02). Section 2 lists what they settled.

## 0. Summary

| Item | Value |
| --- | --- |
| Open census gaps unblocked | 17 (`needs` = `kuluu-next-9mxi`). Section 1 |
| Lock hold | 327 min (5 h 27 min) of tier A. Up to 26 min optional. Request `--ttl 6h`. Two-hold split in section 9 |
| Blocks | P0, then 12 zone blocks in zone order (Z1 to Z12), then P9 |
| Overlap warning | `server:lock` is held now by `survey-4ce9-w38` (`mixed2-w38-796-536-409-791-792`). That hold plans B1 to B14 of the mixed2 sheet, so it may score gaps 570, 431, 734, 471, 411, 562, 394, 555, 467, 468, 151, 572. Read its result file before you take this lock. Run only residuals |
| Flagged members | 8 members cannot run a Kuluu leg or any leg. Section 7 |
| Not run here on purpose | A.M.A.N. Trove members (`27.22`, `27.22.1`, `27.22.2`) run in the [Limbus and Trove sheet](lock-bundle-limbus-trove-runsheet-20261203.md) (bundle `4y3c`). `27.15.2` Rendezvous Point runs in bundle `43ya` (mixed2 B2 and B4) |

## 1. Members and census gaps (matched by scenario text, indices at 2026-12-03)

Index is the 0-based position in `docs/feature-census-gaps.json` `gaps`. Re-derive it by text if the file changed. `needs` is `kuluu-next-9mxi` on every gap below.

| Idx | Census scenario text (exact) | Owner Bead | Member Beads | Block |
| --- | --- | --- | --- | --- |
| 151 | National Chocobo Races: registration, Official Race and Private Race | `f6s0.27.8` | `27.8.5`, `27.8` (`27.8.1` closed) | Z11 |
| 394 | Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray | `f6s0.27.10` (not tracked) | `28.14.1` part 2 (Rabao fixture `rabao-segment-exchange-2001`) | Z6 |
| 411 | Venture Roll: double up, hold fast, bust and collect the table payout | `f6s0.27.13` | `27.13`, `27.13.5`, `27.13.6` | Z5 |
| 431 | Gobbie Mystery Box: trade items for tally and redeem a dial key | `f6s0.27.14` | `27.14` | Z1 |
| 467 | Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards | `f6s0.27.18` | `27.18`, `27.18.2` | Z9 |
| 468 | Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation | `f6s0.27.17` | `27.17`, `27.17.2`, `27.17.4` | Z10 |
| 471 | Chocobo Hot and Cold: field marker, distance-based dig feedback and hunt ending | `f6s0.27.4` | `27.4` | Z2 |
| 519 | Chocobo Racing: combine same-type race trophies into one display | `f6s0.27.19` | `27.19`, `27.78` | Z11 |
| 555 | Orvail Box Key: purchase and one-per-hour refusal | `f6s0.28.14` | `28.14`, `28.14.1` | Z7 |
| 556 | Adoulin notorious monsters: reward-box eligibility, opening and expiry | `f6s0.27.27` | `27.27` | Z8 (tier B) |
| 562 | Stinknix: Celestite stock, purchase and refusal | `f6s0.28.15` | `28.15` | Z5 |
| 570 | Erudite Moogle: synS 11, synS 9 purchase and refusal on list rows 0, 1 and 8, and synS 6 first-visit lines 16746-16763 | `f6s0.28.17` | `28.17`, `28.17.1`, `w7m7`, `yxn4.70` | Z1 |
| 572 | Mog Cowboy: exchange bovine brands for rewards | `f6s0.28.18` | `28.18` | Z12 |
| 586 | Ancestry Moogle: inspect equipment affected by a gender change | `f6s0.28.22` | `28.22` | Z3 |
| 608 | Greyson: voucher and orb exchange menu with non-zero event params (fixture greyson-talk-20082-20085) | `f6s0.27.22` | none in this hold (fixture missing; section 7) | none |
| 619 | Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them | `f6s0.27.1` | `27.1.1` | Z1 |
| 734 | Smithy Moogle: ordinary Talk, eligibility, valid and invalid trade and Moogle Iris settlement | `f6s0.27.31` | `27.31` | Z4 |

Member Beads with no open gap that needs this bundle (listed so nobody schedules them by mistake):

| Member | State | Why it is not a block |
| --- | --- | --- |
| `f6s0.27.15.2` Rendezvous Point | open | Its open gaps (437, 438) need `kuluu-next-43ya`. Fixtures register `lock_bundle` 43ya. Mixed2 B2 and B4 hold the plan |
| `f6s0.27.22`, `27.22.2` (Trove), `27.22.1` (closed) | open | Gaps 600 and 601 need `4y3c`. Only Greyson (608) needs this bundle |
| `yxn4.29` Title NPC (Moozo-Koozo) | open | Gaps 322, 323, 324 are scored. 840 is excluded (server-only draw). Z1 has an optional 6-min re-trial after `kuluu-next-mdpy` |
| `f6s0.27.7.9` Chocobo care re-trial | open | Runs on `xi-trial` chars 9 and 10, not on the lock; blocked by `27.7.8`. Section 7 |
| `f6s0.27.17.4` Event VM work table | open | Kuluu defect. Z10 re-trial checks it. The bug is not a trial |
| `yxn4.69`, `yxn4.70`, `yxn4.82` | open | Kuluu event-menu defects. Section 7 gives the state |

Other uncovered gaps that name this bundle through members: none. Gap 394's owner `f6s0.27.10` is not a member; its fixture is registered to this bundle, so Z6 covers it.

## 2. Evidence already stored (do not repeat)

Source files `docs/9mxi-lock-bundle-paired-observations-<suffix>-20261202.json` (suffixes none, `2`, `3`, `4`, `w30`, `w44`, `zz65`, `zz67`) and `docs/lock-bundle-mixed2-paired-observations-20261203.json`.

- Matched, do not repeat: Geas Fete `???` menu, success lines, refusal; Affi 9700 intro, 9701 menu, key-item price, insufficient silt; Dremi 9700 intro, eligible menu, paid gratuity, vorseal purchase and return; Shabi menu 12784 blank rows; Erudite prize list synS 7 (12 rows, `{Num:7}`); Ancestry zero params and the inspection prompt (Yes and No); Greyson 20082 to 20085 zero params; Venture Roll Game Table menu, join refusals (vrScen 1 and 3), die lost (vrScen 3); Keturah 546 pages; Alangriche 420; Grimslight 900 zero params; gender-token rows (`yxn4.41`).
- Different (open Kuluu Beads, do not re-score for their own sake): Affi blessings query (`27.17.3`), Register of Deeds stars (`yxn4.72`), Dremi eligible row count (`27.17.4`), Dremi and Erudite list windows (`yxn4.82`), hover panes (`yxn4.71`), item-name colour (`yxn4.84`), `Purchase 0 .?` (`yxn4.56`), Venture Roll seat names (`27.13.2`) and countdown clock (`27.13.4`), race announcement colour (`iaz9`), Mog Cowboy count and prize query (`yxn4.62`), Shabi article (`yxn4.46`).
- Reached only on the reference or not at all: Venture Roll vrScen 4, 6, 7 (draw ran in w44), 8 and a second zone; Dremi status (12) and nazar (13, 14); Erudite synS 6, 8 to 11 (scored 6, 8, 9, 10 by `survey-5ef9-w1`; 11 left); Rabao exchange; Alangriche 421 to 429 and 450; Michaela trophy Trade; Smithy settlement; Stinknix; Mog Cowboy award; Ancestry inspection list (`synI`); Valentine spawn (fixture `2221007e`, source-derived, unobserved); Gobbie Mystrix presets (Habitox presets are scored).

## 3. Before the hold (P0)

Run each step in order. Stop on `held by` at any lease or lock command. Touch no fixture before the lock holds.

1. `export BEADS_ACTOR=<your actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6). Read `docs/lock-bundle-mixed2-paired-observations-<date>.json` if it exists and strike gaps it scored.
2. Build: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`. Check the build contains `79d73375` (`git merge-base --is-ancestor 79d73375 HEAD`; it does at HEAD `0384762f`).
3. Static checks that cost no lock time (all ran on 2026-12-03):
   - `python3 scripts/test_synthetic_provider.py`: 229 tests, 2 failures and 3 errors that exist without any change (`test_ancestry_inspection_ids_match_the_registry_and_sources` needs `build/lsb-server` item data; three `W17Fixtures` errors; `test_door_exec_commands_parse_as_lua`). No 9mxi fixture fails for its own logic.
   - `luac -p` on every `.lua` of the 21 fixtures in section 6: no output (syntax passes).
   - `python3 scripts/synthetic_provider.py encode venture-roll-seat-names-0x05d` prints a 0x05D packet (the first four seat names). `inject-command chocobet-odds-0x073` prints `!inject synthetic/chocobet-odds-0x073.bin`.
   - The provider has no `validate` subcommand. The tests above are the validator.
4. Leases: `python3 scripts/lease.py acquire --pool pair` (an `sv*` pair), one `reference-port:<n>`, one key-drive port. Record every lease id.
5. Take the lock: `python3 scripts/synthetic_provider.py lock acquire --ttl 6h --note kuluu-next-9mxi`. All fixtures stage at acquire. Exit code 75 from any launcher means the host gate queued the launch: wait and re-run, never bypass.
6. Restart the map once so that the command overlay `synvalentione` and every Lua overlay load: `docker compose -p xi-survey restart map`. Check `docker logs xi-survey-map-1 2>&1 | grep -i -E "error|Cannot open"` is empty.
7. `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/ref.json` and the same for `nat.json`.
8. Record ids once, read only: `python3 scripts/synthetic_provider.py sql "SELECT charid, charname FROM chars WHERE charname IN ('<ref>','<nat>')"`.
9. Offline staging, both characters offline (clients stopped). `<char>` is the character name.
   - Gobbie (gap 431): `python3 scripts/synthetic_provider.py sql "UPDATE chars SET timecreated=NOW()-INTERVAL 60 DAY WHERE charname='<char>'"`, then `UPDATE char_points cp JOIN chars c ON c.charid=cp.charid SET cp.daily_tally=100 WHERE c.charname='<char>'`, then `DELETE v FROM char_vars v JOIN chars c ON c.charid=v.charid WHERE c.charname='<char>' AND v.varname IN ('gobbieBoxUsed','gobbieBoxHoldingItem')` (fixture `gobbie-box-staging-406-408`).
   - Trophies (gap 519): `python3 scripts/synthetic_provider.py sql "UPDATE item_basic SET flags=flags&~32768 WHERE itemid IN (307,308)"`, then `docker compose -p xi-survey restart map` again, and re-check the log (fixture `michaela-trophy-trade-staging`; whether item data load at map start is unverified).
   - Place both characters in zone 230 for Z1: `python3 scripts/synthetic_provider.py place <char> erudite-moogle-talk-3637-3638`. The `place` command keeps the fixture heading, so no `!pos` heading is needed.
10. Launch settings: baseline profile, 1280x720, no texture pack, addon or overlay, same Clipping Plane, Kuluu Minimum graphics at 30 FPS. Record the effective settings once.
11. Launch both clients with `--character`:
    - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports 59431,59430,59001`
    - Kuluu (no `--server`; `run-client.py` has no such flag and the ports carry the route): `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports 59431,59430,59001,59002`
    - Record both PIDs.

### Rules for every block

- Both clients, same inputs, same order. One GM command per line, sent once, at least 2 s apart (never closer).
- `!pos` takes `x y z zone` and no rotation. A trailing number after the zone would be read as something else. Set the heading with `place` (offline) or by turning in the client. After a cross-zone `!zone` or `!pos`, send a second in-zone `!pos` to fix the height.
- Keep each `!exec` line under 130 bytes (the longest here is 55) and nil-check any `insertDynamicEntity` result. The `synvalentione` command does this inside its Lua file.
- Stop each client with `/shutdown` typed in the client, never `kill -9`. If a client ignores it for 20 s, record the PID, use `kill <pid>` once as the last resort, then `ps -p <pid>`. Never `pkill -f`.
- Typing GM lines: reference through control-port `chat_send`; Kuluu through the agent-socket chat command. `scripts/slash_line.py` is the fallback.
- Capture a frame after each prompt and each list page in both clients. Reference chat text: control-port `chat_log` with the mode code. Kuluu text: frames, plus `kuluu/events.jsonl` when present.
- Blind key scripts drifted in Kuluu menus (zz45, zz54). Read a frame after each step. Do not chain Enter counts.
- Lock release resets the database from baseline. Do not hand-restore rows that the release restores.

## 4. GM lines

Every line is under 130 bytes (UTF-8 count of the text; the longest is 55). Pace at least 2 s apart. `<char>` counts as 15 bytes.

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| G01 | `!zone 230` | 9 | Z1 |
| G02 | `!pos 26 2.1 -5.1 230` | 20 | Erudite Moogle (Z1) |
| G03 | `!exec player:setLocalVar('synS',9)` | 34 | Selector preset N (Erudite, Ancestry, Shabi, Stinknix) |
| G04 | `!exec GetNPCByID(17719720):setPos(24.0, 2.1, -4.0, 216)` | 55 | Reveal the Erudite event actor (G04 to G06, registry `event_actor_commands`) |
| G05 | `!exec GetNPCByID(17719720):setUntargetable(false)` | 49 | Same |
| G06 | `!exec GetNPCByID(17719720):setStatus(0)` | 39 | Same |
| G07 | `!pos -150 -2 60 230` | 19 | Valentine view (Z1) |
| G08 | `!synvalentione` | 14 | Show the decorations and Valentione NPCs |
| G09 | `!synvalentione dyn` | 18 | Add one dynamic model-1293 NPC |
| G10 | `!synvalentione off` | 18 | Hide them (cleanup) |
| G11 | `!zone 234` | 9 | Z2 |
| G12 | `!pos 26.761 0.871 -92.187 234` | 29 | Keturah |
| G13 | `!zone 236` | 9 | Z3 |
| G14 | `!pos 52 8.5 -223.5 236` | 22 | Ancestry Moogle |
| G15 | `!exec player:setLocalVar('synI',2)` | 34 | Ancestry inspection list (1 one item, 3 none, 0 reset) |
| G16 | `!zone 237` | 9 | Z4 |
| G17 | `!pos -82.82 2.0 -28.5 237` | 25 | Smithy Moogle |
| G18 | `!exec player:setLocalVar('synSettle',1)` | 39 | Smithy settlement route |
| G19 | `!additem 9949 2` | 15 | Moogle Iris |
| G20 | `!additem 20663` | 14 | Smithy valid weapon |
| G21 | `!zone 245` | 9 | Z5 |
| G22 | `!pos -55 4.999 -69.3 245` | 24 | Lower Jeuno table 17780925 |
| G23 | `!exec player:setLocalVar('vrScen',5)` | 36 | Venture Roll scenario N (0 resets) |
| G24 | `!pos -51.072 5.149 -119.2 245` | 29 | Stinknix |
| G25 | `!exec player:setLocalVar('synC',4096)` | 37 | Stinknix probe item id |
| G26 | `!exec player:setLocalVar('synPrice',1000)` | 41 | Stinknix probe price |
| G27 | `!zone 247` | 9 | Z6 |
| G28 | `!pos 3 8 117.5 247` | 18 | Rabao |
| G29 | `!exec player:setLocalVar('synU',2)` | 34 | Rabao balance preset (1 to 4 balance 0, 1500, 3000, 150000; 5 to 8 with flag 1 clear) |
| G30 | `!zone 256` | 9 | Z7 |
| G31 | `!pos 26 -0.15 -99 256` | 21 | Shabi |
| G32 | `!zone 288` | 9 | Z9 |
| G33 | `!pos -238 0 609.5 288` | 21 | Zi'Tah `???` 17957437 |
| G34 | `!addkeyitem 2895` | 16 | Geas Fete key item |
| G35 | `!exec player:setLocalVar('gfRefuse',2)` | 38 | Refusal route (0 resets) |
| G36 | `!exec player:setLocalVar('gfReward',2)` | 38 | Payout route (0 resets) |
| G37 | `!addcurrency escha_silt 1000` | 28 | Silt balance for Affi |
| G38 | `!pos -357 0.11 -170.5 288` | 25 | Affi, then the Register of Deeds at -357 0.16 -169 |
| G39 | `!exec player:setLocalVar('vsXSilt',30)` | 38 | Affi 7483 refusal |
| G40 | `!pos -494.02 -0.34 136.41 288` | 29 | Grimslight |
| G41 | `!zone 289` | 9 | Z10 |
| G42 | `!pos -10 -34 -457 289` | 21 | Dremi |
| G43 | `!exec player:setLocalVar('vsScen',7)` | 36 | Dremi and Shiftrix scenario N (1 to 14) |
| G44 | `!zone 291` | 9 | Shiftrix |
| G45 | `!pos -502 -19.4 -484 291` | 24 | Shiftrix |
| G46 | `!zone 70` | 8 | Z11 |
| G47 | `!pos -499.454 0 -371.542 70` | 27 | Alangriche (no rotation) |
| G48 | `!pos -319.419 0 -527 70` | 23 | Michaela |
| G49 | `!additem 303 1` | 14 | Trophy probe cup (also 304, 307, 375) |
| G50 | `!pos -311.232 -4 -428 70` | 24 | Chocobet clerk (optional) |
| G51 | `!zone 100` | 9 | Z12 |
| G52 | `!pos -143.343 -59.835 233.347 100` | 33 | Mog Cowboy |
| G53 | `!additem 2677 12` | 16 | Bovine brand cards |
| G54 | `!exec player:setLocalVar('synAward',1)` | 38 | Cowboy award route |
| G55 | `!zone 261` | 9 | Z8 (tier B) |

Packet lines (`!inject synthetic/<name>.bin`) come from `python3 scripts/synthetic_provider.py inject-command <fixture>`. The Erudite event actor lines (G04 to G06) are the `event_actor_commands` of the registry entry, copied exactly.

## 5. Order and why

Order: P0, Z1 (230), Z2 (234), Z3 (236), Z4 (237), Z5 (245), Z6 (247), Z7 (256), Z9 (288), Z10 (289, 291), Z11 (70), Z12 (100), Z8 (261, tier B, last), P9. Each zone is entered once. Blocks are numbered by the gap table, not by run order.
Tier A rows have a Kuluu leg that runs. Tier B rows run only when more than 60 min of the hold remain. If a prior hold scored a row, skip it.
Reference runs first in every step of every block. Kuluu runs the same input next, in the same order, in the same session state. The reference gate X27 persists across events in one process (`27.17.4`), so keep the Dremi event order identical on both clients.

## 6. Blocks

All expected results are `unknown, observe` unless a stored source is named. Fixture selectors are `player:setLocalVar` names; reset each to 0 at the end of its block.

### Z1. Zone 230 Southern San d'Oria 42 min (plus 6 optional)

Gaps 570, 431, 619. Members `w7m7`, `28.17`, `28.17.1`, `27.14`, `27.1.1`. Characters start here from P0 step 9, so G01 is only needed after a restart.

**E1 Erudite Moogle, 20 min.** Fixture `erudite-moogle-talk-3637-3638`. Actor 17719722 (visible Erudite Moogle) and the event actor 17719720 (script `blank`). Research: [erudite-moogle-research-20261202.md](erudite-moogle-research-20261202.md).

| Step | Ordered inputs (reference first, then Kuluu) | Capture | Expected |
| --- | --- | --- | --- |
| E1.1 | G01 if needed; G02; G04, G05, G06 (each 2 s apart); target 17719720 by cycling; G03 with 6 | Frame at each page; reference `chat_log` | First-visit lines 16746 to 16763, then the 100-point menu (unknown which event the reference runs on 17719722; `w7m7` Q: block 352 vs 354) |
| E1.2 | Talk to 17719722 with synS 6 and compare with the event actor | Frames | Resolves `w7m7` acceptance 2 and 3 (3637 lines 16732-16745, 3638 desk 16746-16778) |
| E1.3 | G03 with 9: Talk, Purchase, list rows 0, 1 and 8, each with Yes then No | Frame per row and per confirm | Rows 0, 1, 8 give 16770, 16772 and 16771 (scripted) |
| E1.4 | G03 with 11, Talk, repeat the list | Frame | Open: synS 11 never ran. Observe |
| E1.5 | G03 with 8 (4 points): choose any row | Frame | 16769 (scored by `survey-5ef9-w1`; one control frame only) |

Scorecard rows (reuse, all `different` or `missing` today, re-trial only to confirm no new change): `npc: Erudite Moogle prize list: standard bottom-left menu window ...` (`yxn4.82`), `npc: Erudite Moogle prize list: item-description hover pane ...` (`yxn4.71`), `npc: Erudite Moogle confirm line 'Purchase 12 pinches of pungent powder for 10 points?': item name highlighted ...` (`yxn4.84`), `npc: Erudite Moogle confirm menu with an item id 0 slot: prompt 'Purchase 0 ?' ...` (`yxn4.56`). Matched, reuse as controls: `npc: Erudite Moogle prize list keeps 12 rows with raw row ids ({Num:7}) and Back returns to the question`. Proposed (new, family `npc`): `Erudite Moogle first-visit lines 16746-16763`, `Erudite Moogle synS 9 purchase and refusal on rows 0, 1 and 8`, `Erudite Moogle synS 11 desk state`.
Kuluu readiness: runs. `yxn4.70` landed in `79d73375`; the w44 paired run matched the 12-row list. The Kuluu event actor 17719720 is driven by event block 352 (`EventVm::driving_block`, `ffxi-event/src/vm.rs`); a difference at E1.2 is a finding, not a fixture fault.
Restore: G03 with 0. Nothing in the database changed.

**V1 Valentine decorations, 10 min.** Fixture `valentione-spawn-230` (command overlay `synvalentione`, loaded by the map restart of P0 step 6). Bead `27.1.1`. Research: [provider-gap-staging-recipes-20261202.md](provider-gap-staging-recipes-20261202.md) section Gap 576.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| V1.1 | G07, then the same line again (second in-zone `!pos`); face east; capture with no spawn | Frame, reference `lua game.entity(530,'Name')` and `'Render.Flags0'` | Baseline: actor 530 hidden |
| V1.2 | G08 on each client's own session (one GM command per client) | Frames of model 1293 at about (-160.3, -2.0, 54.3) and the Valentione NPCs (17719656 to 17719659) | Decorations appear. NPCs are inert (no `Valentione_Single` script in LSB `73e01519`) |
| V1.3 | G09 (dynamic NPC 2 yalms east) | Frame | One extra model-1293 NPC (nil-checked `insertDynamicEntity`) |
| V1.4 | G10 | Frame | All hidden again |

Do not use the entities command on the reference: it drops nameless actors. Read `game.entity(530,'ServerId')`, `'Name'`, `'Render.Flags0'`. For Kuluu use the agent socket entity query (Kuluu has no 0x00E special path for decorations; it draws what the packet carries).
Scorecard rows: none exist (family `content`, seasonal events). Proposed (new): `Valentine decorations: model 1293 actors appear when the server spawns them (synthetic provider)`, `Valentione NPCs: appear and are inert (synthetic provider)`, `Valentine dynamic NPC with model 1293 (synthetic provider)`.
Kuluu readiness: runs for what the packet carries. Whether Kuluu draws model 1293 is the result.
Restore: G10 (mandatory; the command lives in the running map until it restarts). Lock release removes the overlay.

**G1 Gobbie Mystery Box, Mystrix (Z1), 12 min.** Fixture `gobbie-mystrix-presets-4000-4014` (actor 17719641). Staging SQL of P0 step 9 must be done. Pose: `!pos 106 4 53.5 230`. Bead `27.14`. Habitox presets 797-816 in Port San d'Oria (zone 232) are scored; Mystrix is the second sample of the alias.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| G1.1 | Talk with all selectors 0 (image flow): intro (event 4000), dial list | Frame per page | Image handler runs (real logic). Rows and costs 10 and 50 |
| G1.2 | `!exec player:setLocalVar('synS',2)` (default tally 100), Talk; synS 3 (special dial used); synS 4 (all four used) | Frame of the dial list per preset | Used dials grey; special label per `27.14.1` |
| G1.3 | synS 0, `!exec player:setLocalVar('synT',1)`, trade any item from the Items menu | Frame | Event 4003 with the item id in p0 (no tally logic) |
| G1.4 | Trade key 8973 (`!additem 8973 1`): redeem for a dial | Frame per prompt, inventory | KEY_TRADE flow of the image handler |

Scorecard rows (reuse): the 11 `Gobbie Mystery Box ...` and `Habitox ...` rows (9 matched, `Habitox’s special dial label ends at its tally cost` and `Habitox's used Special dial label reads already opened` different). Proposed (new, family `npc`): `Gobbie Mystery Box (Mystrix) dial list and used-dial states`, `Gobbie Mystery Box tally trade presets (event 4003)`.
Kuluu readiness: runs on the generic event path (13 earlier rows matched). Restore: selectors 0; lock release resets the inventory and char vars.

**T1 Title NPC, optional 6 min.** Fixture `title-npc-talk-674-675`, actor 17719498, pose `!pos 83.91 -0.011 117.566 230`. Only worth running after `kuluu-next-mdpy` lands. Gaps 322 to 324 are scored; 840 is server-only. Skip when `mdpy` is open.

### Z2. Zone 234 Bastok Mines 8 min

Gap 471. Member `27.4`. Fixture `keturah-talk-546-550`, actor 17735852. Pose G11, G12 (pose twice).

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z2.1 | Talk five times (events 546, 547, 548, 549, 550); at each page take a frame | Frame per menu and page | 546 pages up to "VCS officials have been spending..." (matched, w44). 547 to 550: unobserved, observe |

Not producible: the field marker, distance-based dig feedback, fatigue and hunt ending need a registered chocobo, a chocograph and server dig logic. The overlay is menus only. Record `unpaired (not producible)` for those three parts and score only the menus. No Bead covers a dig provider (section 7 recommendation).
Scorecard rows (reuse): `activities: Chocobo Hot and Cold: Keturah event 546 pitch pages up to 'VCS officials have been spending...'` (matched), `npc: Event text: highlighted keyword runs ('new', 'original') draw in the reference highlight colour` (different, `yxn4.84`). Proposed: `Chocobo Hot and Cold: Keturah events 547 to 550 menus and pages`.
Kuluu readiness: menus run; dig feedback has no Kuluu owner (`ActionKind::ChocoboDig` is the plain dig only). Restore: none.

### Z3. Zone 236 Port Bastok 15 min

Gap 586. Member `28.22`. Fixture `ancestry-moogle-talk-479-480`, actor 17744239. Pose G13, G14. Research: [ancestry-moogle-research-20261202.md](ancestry-moogle-research-20261202.md). Fixture `2221007e` added the update reply (messages 14212 and 14213 per item and the count).

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z3.1 | G03 with 6 (so the reply is the cooldown inspection), G15 with 2 (four items), Talk, answer Yes at `Have the moogle check?` | Frame per message and per item line | 14212 per item and 14213 with the count. Source-derived, unobserved on both clients |
| Z3.2 | G15 with 1 (one item); G15 with 3 (none); G15 with 99 | Frame each | Count line only for 1; none-found variant for 3 |
| Z3.3 | G15 with 2 again, answer No | Frame | Event ends (matched in w44) |
| Z3.4 | G03 with 3 (479 with race 1, 86400 s left), then 4 (race 5), then 5 to 7 (480 refusals); Talk each | Frame per variant | Welcome lines with the preset parameters. Unobserved |

Scorecard rows (reuse): `npc: Ancestry Moogle: cooldown inspection prompt 'Have the moogle check?', Yes and No paths` (matched), `npc: Ancestry Moogle: events 479 and 480 with zero params print the welcome and website-hint lines` (matched). The 13 `lobby: Ancestry Moogle ...` rows (9 missing) belong to `f6s0.32.7.x` and are not in this block. Proposed (new, family `npc`): `Ancestry Moogle inspection item list lines 14212 and 14213 per item and count (synthetic provider)`, `Ancestry Moogle inspection with one item and with none`, `Ancestry Moogle event 479 preset parameters (race, face, size, time left)`.
Kuluu readiness: the inspection prompt runs. The item-list update reply path (c2s 0x05B option 3, s2c 0x05C reply) uses the generic event update path; whether Kuluu sends option 3 is the finding. The Ancestry preview scenes (`f6s0.32.7.1` to `.3`) are not implemented and are out of scope.
Restore: G15 with 0 and G03 with 0.

### Z4. Zone 237 Metalworks 15 min

Gap 734. Member `27.31`. Fixture `smithy-moogle-talk-1057`, actor 17748198, target index 230. Pose G16, G17. Note: the registry entry says `lock_bundle: kuluu-next-57fz`; the gap and member name this bundle, and the overlay stages at every hold.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z4.1 | Talk (event 1057) | Frame | One line `The blacksmiths' guild here is huge, kupo! ...` (matched, 2026-11-30) |
| Z4.2 | Trade Hume M Boots from Main Menu > Trade | Frame | Event 1058, p0 0, lines 11506 and the Iris text (matched, 2026-11-30) |
| Z4.3 | G18, G19, G20; Trade 20663 with the Iris in the bag | Frame per prompt | 1059 with the weapon id; 11527 then the confirm query 11528, default No |
| Z4.4 | Answer Yes; read the line the overlay prints | Frame, inventory | The overlay prints `Event 1059 ended with option N.` If N is not 1 set `synYes` to N and repeat Z4.3 |
| Z4.5 | Trade Hume M Boots (invalid) | Frame | 1058 refusal lines |
| Z4.6 | `!delitem 9949`, Trade 20663 (no Iris) | Frame | 1058 with the no-Iris text |

Scorecard rows (reuse): `npc: Smithy Moogle synthetic reforge preview: scrolling query and item name presentation` (different, `yxn4.10`), `npc: Smithy Moogle synthetic reforge preview: item detail follows selection` (different, `2okx`), `movement: Standing on a floor edge stays grounded after an NPC event ends (Metalworks beside Smithy Moogle)` (different, `f6s0.63`). Proposed: `Smithy Moogle: valid weapon with Moogle Iris starts 1059 with the settlement query`, `Smithy Moogle: invalid trade and no-Iris refusal lines`.
Kuluu readiness: runs (generic trade event). The settlement (item grant, Iris use) is synthetic. Restore: `!exec player:setLocalVar('synSettle',0)`, `synE` 0.

### Z5. Zone 245 Lower Jeuno 47 min

Gaps 411, 562. Members `27.13`, `27.13.5`, `27.13.6`, `28.15`.

**VR1 Venture Roll, 35 min.** Fixture `venture-roll-game-table-talk-10073-10075` (scripted mode `vrScen` 1 to 8, overlay `Game_Table.lua`, Bead `27.13.5`). Table 17780925; tables 17780926 and 17780927 share the script. Pose G21, G22. Research: [venture-roll-research-20261202.md](venture-roll-research-20261202.md). Seat names: inject `venture-roll-seat-names-0x05d` after the start step (or set `vrNoNames` 1 to skip). Start parameters `vrWaiting`, `vrSize`, `vrFee`, `vrTime` default 1, 4, 300, 180.

Run with one character per client at the same table only if both could join; the overlay treats seat 0 as the local player and the other seats as synthetic, so each client plays alone.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| VR1.1 | G23 with 4, Talk, Join, then wait; press Esc | Frames of 9608 and the leave | 9608 `There are currently 1/4 players at the table...`; Esc ends the event (zz21 Q5, reference) |
| VR1.2 | G23 with 5, Talk, Join, wait, start (9610, 9611), inject the 0x05D seat names, Double up (9612, 9613), Hold fast, results, winner | Frame per step; `xi.packets.last(true,0x5b)` and `(true,0x5c)` on the reference | Full game, own win. Reference prints seat names; Kuluu prints empty names (`27.13.2`) |
| VR1.3 | G23 with 6 (another seat wins) | Frames of the results | Winner name line with another seat |
| VR1.4 | G23 with 7 (draw) | Frames | 9620 `The game has ended in a draw!` with seat totals (scored, w44; one control run) |
| VR1.5 | G23 with 8 (abort at the first turn) | Frame | 9625 |
| VR1.6 | Bust and collect: vrScen 5 with a high double-up count (answer Yes until the total busts); then vrScen 5 with Hold fast on the first query | Frames | Bust line and collect-the-pot line (unobserved) |
| VR1.7 | Second table: walk to 17780926 at (-59, 4.999, -73.7); repeat VR1.2 | Frames | Same lines and a different gil fee if `vrFee` differs. This is the nearest to the second zone the fixture allows |

Scorecard rows (reuse): `npc: Venture Roll: Game Table talk lines, menu and manual (Lower Jeuno)`, `npc: Venture Roll: join refusals (table full, not enough gil)`, `npc: Venture Roll: die lost at the join prints 'Someone has dropped the die down the drain!'` (all matched); `npc: Venture Roll: primary roll, double up, hold fast and results lines name each seat`, `npc: Venture Roll: draw ending prints seat totals and 'The game has ended in a draw!'` (different, `27.13.2`), `npc: Venture Roll: game countdown clock shown top-left from the start reply` (different, `27.13.4`). Proposed (new, family `npc`): the vrScen 4 to 8 rows in section 'Proposed scorecard rows' of the research (waiting line and Esc, start line with minutes, double up query and new total, bust, hold fast, winner), and `Venture Roll: second table 17780926 shares the flow`.
Kuluu readiness: Kuluu runs the 0x05B and 0x05C round trip. Missing: s2c 0x05D seat-name fill (`kuluu-next-f6s0.27.13.2`, open) and the countdown clock (`27.13.4`, open). Expected `different` on seat names and clock; record them against those Beads, do not score a missing feature without the reference beside it.
The second zone of `27.13.6` (Nashmau 53, both San d'Oria, Port Bastok, Windurst, Upper and Port Jeuno) has no overlay: see section 7.
Restore: G23 with 0 (`vrScen` resets; the probe presets return).

**ST1 Stinknix, 12 min.** Fixture `stinknix-shop-20070-20071`, actor 17780841. Pose G24. Bead `28.15`.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| ST1.1 | All selectors 0, Talk | Frame of the shop window | The image seven-item shop (baseline of the generic shop window) |
| ST1.2 | G25, G26 (probe row: item 4096 at 1000 gil), Talk, Buy | Frames of the list, quantity, confirm | Probe row visible. Real shop buy logic |
| ST1.3 | Buy with less than 1000 gil in the bag (`!setgil 500` first; restore with `!setgil 5000`) | Frame | Insufficient-gil refusal |
| ST1.4 | Full bag: `!additem` until full, buy | Frame | Full-bag refusal (matched in a vendor row at Ostalie; reuse) |
| ST1.5 | `!exec player:setLocalVar('synS',1)` Talk (event 20070), then 2 (20071) | Frame each | Pinned shop events. Observe |

Scorecard rows (reuse): the five `vendor: Vendor ...` rows named in gap 562 (matched). Proposed: `Stinknix shop: seven image rows and the probe row`, `Stinknix events 20070 and 20071 (synthetic provider)`. The Celestite stock itself is unknown (the fixture does not know it); record that.
Kuluu readiness: runs (generic shop). Restore: `synC`, `synPrice`, `synS` to 0.

Greyson (gap 608) shares this zone but has no runnable fixture: section 7.

### Z6. Zone 247 Rabao 12 min

Gap 394. Member `28.14.1` part 2. Fixture `rabao-segment-exchange-2001`, actor 17789079, overlay `qm5.lua` mounted at `Rabao/npcs/qm5.lua`. Pose G27, G28. Research: [orvail-odyssey-segment-research-20261202.md](orvail-odyssey-segment-research-20261202.md). Open: whether the image already ships `npcs/qm5.lua`; check `docker exec xi-survey-map-1 ls /server/scripts/zones/Rabao/npcs/qm5.lua` and the map log after the restart.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z6.1 | `!exec player:setLocalVar('synS',1)`, G29 (balance 1500), Talk (event 2001) | Frame per row | Rows by balance and flag; first run, unobserved |
| Z6.2 | Pick the exchange row; read 12208 and the 12211 cap | Frame | Prompts 12208 and the cap text |
| Z6.3 | Amplifier menu (12208, 12239); inject nothing | Frame | Unobserved |
| Z6.4 | synU 1 (balance 0), synU 5 (balance 0, flag 1 clear), synU 4 (150000) | Frame each | Refusal and capped variants |

Scorecard rows: none yet for the Rabao exchange (family `npc`). Reuse `npc: Shabi Orvail Box Key purchase: success lines and gil debit (synthetic provider)` for the style of the row. Proposed (new): `Rabao Mog Segment exchange menu rows by balance and flag`, `Rabao Mog Segment exchange: cap text 12211`, `Odyssey Moogle Amplifier menu 12239`.
Kuluu readiness: the menu part runs. The quantity entry is the number input of opcode 0x71; Kuluu has none (`kuluu-next-yxn4.7`, open; a search of `kuluu`, `kuluu-session`, `ffxi-event` for `NumberInput`, `number_input` and `passinpu` found nothing). Segment balance display needs `kuluu-next-f6s0.27.10.1` (open). Run the Kuluu leg as far as the prompt and record `unpaired (blocked: kuluu-next-yxn4.7)` for the amount step.
Restore: `synS` and `synU` to 0.

### Z7. Zone 256 Western Adoulin 15 min

Gap 555. Member `28.14`, `28.14.1` part 1. Fixture `shabi-talk-5300`, actor 17826177 (overlay `Rewardox.lua`). Pose G30, G31.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z7.1 | G03 with 2, Talk | Frame of the offer menu | Offer menu 12784 with blank rows. Matched for visible behaviour (w30); reference menu is bottom-left, Kuluu draws a centred titled window (`yxn4.82`) |
| Z7.2 | `!exec player:setLocalVar('synU',99)`, `synU3` 0, `synU4` 1065; choose the key | Frame, gil | Success lines and the 10000 gil debit (scored zz65) |
| Z7.3 | `synU3` 1; talk again at once and choose the key | Frame | Reference: silent refusal. Kuluu: record whether Kuluu shows a refusal choice (open question from mixed2) |
| Z7.4 | Choose `Never mind.` on the offer menu | Frame | Event ends with option 3 (this checks the raw row id fix `79d73375`) |

Scorecard rows (reuse): the five `npc: Shabi ...` rows (2 matched; `different`: window `yxn4.82`, article `yxn4.46`; `missing`: item-description pane `yxn4.71`). Proposed (new): `Shabi Orvail Box Key hourly refusal is silent on both clients`, `Shabi Never mind returns option 3`.
Kuluu readiness: runs. `yxn4.69` landed in `79d73375` (blank-row raw ids). The bead stays open until a paired Shabi re-trial; Z7.4 is that check. Restore: `synU`, `synU3`, `synU4`, `synS` to 0.

### Z9. Zone 288 Escha - Zi'Tah 30 min

Gap 467. Members `27.18`, `27.18.2`. Fixtures `geas-fete-qm-affi-register-9200-9708` (`???` 17957437, Affi 17957449, Register of Deeds 17957450) and `grimslight-talk-900` (17957420). Research: [geas-fete-research-20261202.md](geas-fete-research-20261202.md). Matched earlier: `???` menu, success lines, refusal, Affi menus and price, insufficient silt. Run only the open parts.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z9.1 | G32, G33 (pose twice); G34; G36 (payout route); G37; Talk `???`, pick a row, Yes at `Commence battle?` | Frames; Currencies 2 before and after | Five lines (tooth/trinket vanish, time limit, monster appears, +100 silt, +5 beads) and the totals update after reopening Currencies 2 (stored: totals pushed by SQL, so also run `python3 scripts/synthetic_provider.py sql "UPDATE char_points SET escha_silt=1100, escha_beads=25 WHERE charid=<id>"` only if the totals do not move) |
| Z9.2 | G35 with 2 before Yes: expect reopen after 7689; then G35 with 10 | Frames | Refusal lines 7689 to 7696; with 10 also 7718 with the key item. Matched for 2; 10 unobserved |
| Z9.3 | `!exec player:setLocalVar('gfMask',5)` Talk | Frame | Sparse menu (rows by 5) |
| Z9.4 | G38 (Affi) with G39, Talk, buy a key item | Frame | 7483 refusal (matched). Affi blessings query is a known `different` (`27.17.3`) |
| Z9.5 | Register: `!exec player:setLocalVar('rdS',1)` at -357 0.16 -169, Talk | Frame | Stars rows (known `different`, `yxn4.72`; Kuluu font lacks the glyphs) |
| Z9.6 | G40, Talk Grimslight with params zero | Frame | `You are unable to procure anything.` (matched, w44) |

Scorecard rows (reuse): `content: Geas Fete: Zi'Tah ??? key item menu, paging and Esc`, `content: Geas Fete: success lines (Zi'Tah ??? key item accepted)`, `content: Geas Fete: refusal without the key item`, `npc: Affi (Escha Zi'Tah) event 9700 introduction lines`, `npc: Affi event 9701 main menu rows`, `content: Affi: Tribulens key item price line and default choice`, `content: Affi: insufficient silt refusal`, `npc: Escha - Zi'Tah Grimslight event 900 with zero params prints 'You are unable to procure anything.'` (all matched). Different: `content: Affi: area blessings query window`, `content: Register of Deeds: notorious monster star rows`. Proposed (new): `Geas Fete: silt and bead reward lines 7713 and 7715 with Currencies 2 totals`, `Geas Fete: refusal with key item 7718`, `Geas Fete: sparse offer menu (gfMask 5)`.
Kuluu readiness: runs (the Kuluu success path ran in zz29). Zone name display depends on `kuluu-next-n2df.15` (open). Restore: `gfRefuse`, `gfReward`, `gfMask`, `rdS`, `vsXSilt` to 0; `!delkeyitem 2895` if unused; the database resets at release.

### Z10. Zone 289 Escha - Ru'Aun and Zone 291 Reisenjima 43 min

Gap 468. Members `27.17`, `27.17.2`, `27.17.4`. Fixtures `dremi-talk-9700-9704` (Dremi 17961711) and `vorseal-shiftrix-9700-9704` (Shiftrix 17969977). Research: [escha-vorseal-research-20261202.md](escha-vorseal-research-20261202.md), [dremi-query-menu-mask-research-20261202.md](dremi-query-menu-mask-research-20261202.md). Matched earlier: intro, paid gratuity, vorseal purchase (scenario 7), return (9). Run the open parts in this order on both clients without restarting either client: scenario 12 and 13 and 14 first (not yet run), then the work-table check.

Keep the same event order on both clients (the reference keeps work table X27 across events; Kuluu zeroes it per event, `27.17.4`).

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z10.1 | G41, G42 (pose twice). G43 with 3, Talk, read the eligible main menu | Frame | Eligible menu: reference 8 rows without area blessings after earlier flags-0 runs; Kuluu 9 rows (`different`, `27.17.4`) |
| Z10.2 | G43 with 4, 5, 6 in turn (key item counts 0, 3, 5): Receive key items, buy the reaper key | Frame per count | Option word 0x0104, message 6398. Kuluu list is a centred window with 11 rows (`yxn4.82`) |
| Z10.3 | G43 with 8 (page 2), 10 (effects), 11 (temporary items) | Frame per page | Scored in zz54 as different or undecided; one control frame each |
| Z10.4 | G43 with 12 (status): `!exec player:setLocalVar('vsStatus',1)`, Talk (no event); then `vsStatus` 3 | Frame, status ribbon | Status 602 shown with glows line (7835) and wanes line (7829). Never reached on either client |
| Z10.5 | G43 with 13 (nazar count 9), 14 (count 10), Talk | Frame | Nazar rows. Never reached |
| Z10.6 | G44, G45 (pose twice); G43 with 3, Talk Shiftrix | Frame | Introduction with the male form `Man` (matched, `yxn4.41`); Reisenjima glows 7862, wanes 7856 for `vsStatus` |
| Z10.7 | Back in 289 (G41, G42): `!exec player:setLocalVar('vsReset',1)`, G43 with 3, Talk. Repeat the same eligible menu | Frame | Work-table check: with an earlier 9700 flags-6 run the reference hides rows 1 to 3 (`27.17.4` acceptance a to f) |

Scorecard rows (reuse): `content: Dremi eligible query menu rows ...` family, in particular `npc: Dremi eligible query menu row visibility (synthetic provider)` (different, `27.17.4`), `npc: Dremi key item and temporary item lists: menu window placement, visible rows and scroll bar (synthetic provider)` (different, `yxn4.82`), `content: Escha Ru'Aun: Dremi is targetable and named (synthetic provider)` (different, `n2df.17`). The 10 matched Dremi rows are controls. Proposed (new, family `content`): `Dremi status (scenario 12): glows and wanes lines with the status ribbon`, `Dremi nazar counts 9 and 10`, `Shiftrix status lines 7862 and 7856`.
Kuluu readiness: the Kuluu leg ran in zz45 and zz54 (the targeting method was not recorded); `kuluu-next-n2df.17` (Dremi not targetable by `/target`) is still open. If Kuluu cannot target Dremi, record `unpaired (blocked: kuluu-next-n2df.17)`. `27.17.4` is open, so scenario Z10.1 and Z10.7 stay `different` until it lands. Status ribbon needs `kuluu-next-f6s0.27.17.1`.
Restore: `vsScen`, `vsStatus`, `vsReset` to 0. `lock release` resets `char_points` and key items.

### Z11. Zone 70 Chocobo Circuit 35 min (plus 10 optional)

Gaps 151, 519. Members `27.8`, `27.8.5`, `27.19`, `27.78`. G46 first.

**CR1 Alangriche, 20 min.** Fixture `alangriche-talk-420-429-450`, actor 17063941. Pose G47. Research: [chocobo-races-research-20261202.md](chocobo-races-research-20261202.md). The overlay sends zero parameters, so only the unregistered paths run. Event 420 is matched; run 421 to 429 and 450.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| CR1.1 | Talk once per event, in order: 421, 422, 423, 424, 425, 426, 427, 428, 429, 450. After each, end the event | Frame per page; `xi.packets.last(true,0x5b)` option | Zero-param pages per event. 427 stalls on the desk menu path (see below) |
| CR1.2 | At 427 try one choice per row | Frames, c2s option log | Unregistered branch only (no scripted `0x05C` replies yet) |

Scorecard rows (reuse): `activities: Chocobo race desk: Alangriche event 420 welcome, 'What do you say?' choice and Tell me more history pages` (matched), `chat: Chocobo race signup announcements (mode 161) draw in the reference dimmed colour` (different, `iaz9`). Proposed (new, family `activities`): `Chocobo race desk: Alangriche events 421 to 426 zero-parameter pages`, `... event 427 desk menu at zero parameters`, `... events 428, 429 and 450`.
Kuluu readiness: runs for events whose bytecode does not reach opcode 0xBF. Event 427 reads race data through 0xBF; Kuluu's opcode width table has a fixed size of 10 and no data source, so the VM desynchronises (`kuluu-next-f6s0.27.8.2`, open P2; data source `27.8.3`, open). Expect a Kuluu stall or garbage at 427. Record `unpaired (blocked: kuluu-next-f6s0.27.8.2)` for 427. The scripted reply overlay `kuluu-next-f6s0.27.8.4` is open, so the reference also reaches only the unregistered desk paths.

**CR2 Michaela trophy Trade, 15 min.** Fixtures `michaela-talk-404-405` (actor 17064140, index 204) and `michaela-trophy-trade-staging`. Pose G48. P0 step 9 staged the Rare flag SQL and the second map restart. Run [lock-fixtures-survey-5ef9-w13-20261203.md](lock-fixtures-survey-5ef9-w13-20261203.md) section 3.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| CR2.1 | Talk once (404 greeting), end the event | Frame | Matched control (2026-11-30) |
| CR2.2 | G49 twice (cups 303, Ex not Rare), Trade two 303 | Frame, inventory before and after | Event 404 or 405 with p0 303, p1 2, p2 0 (probe parameters; retail combine ids are undecoded) |
| CR2.3 | `!additem 304 1`, Trade 303 with 304 (mixed) | Frame | Same event with p2 1 |
| CR2.4 | Trade one 303 and cancel (Never mind, or Esc) | Frame | Event ends, inventory unchanged |
| CR2.5 | `!additem 307 1` twice (the SQL cleared the Rare flag), Trade the pair | Frame | Same, with trophy ids. Optional: `!additem 375 1` stand |

Nothing is consumed or given. Scorecard rows (reuse): `npc: Michaela synthetic event 404 greeting and main choices`, `npc: Michaela synthetic event 405 engraving confirmation` (matched), `activities: Chocobo Racing: Michaela event 405 engraving text with zero item parameters (synthetic provider)` (different, `yxn4.56`), `npc: Michaela synthetic stand submenu presentation` (different, `yxn4.10`). Proposed (new): `Chocobo Racing trophy Trade of two same-type cups (event and parameters)`, `... mixed pair`, `... cancel keeps the inventory`.
Kuluu readiness: runs (Trade starts the generic event). No trophy-storage handler exists in Kuluu; the result is the event text. Restore: `lock release` resets `item_basic` and the inventory.

**CB1 Chocobet clerk and race packets, optional 10 min.** Fixture `chocobet-clerk-talk-212` (pose G50), `chocobet-odds-0x073`, `cr074-race`, `cr069-race`. Set `synBoard` 1, Talk, choose 2 (odds board) and inject `chocobet-odds-0x073` after the window opens. Kuluu has no decoder for s2c 0x069, 0x073 or 0x074 (a search of `kuluu-session` and `ffxi-proto` found none for the race packets; `kuluu-next-f6s0.27.45` and `.46` are open). Run for the reference only and record `unpaired (blocked: kuluu-next-f6s0.27.8.3)`.

### Z12. Zone 100 West Ronfaure 10 min

Gap 572. Member `28.18`. Fixture `mog-cowboy-talk-71-78`, actor 17187573 (`Moogle`). Pose G51, G52. First hold with the award route (`synAward`).

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| Z12.1 | G53, G54, Talk | Frame | Event 72 with p0 12: `You've got yerself 12 bovine brands, pardner.` (scored, `different`, `yxn4.62`) |
| Z12.2 | Pick a prize, answer `Giddy-up` | Frame | The overlay prints `Event 72 ended with option N.` and exchanges the cards for the prize (default 4096, cost 1 card) |
| Z12.3 | Check inventory | Frame | Cards reduced by `synCost`, prize gained. The prize id and cost are probes, not retail rules |

Scorecard rows (reuse): `npc: Mog Cowboy (synthetic event 71): intro text, 'Lend a hand?' menu and the stampede tale pages` (matched), `vendor: Mog Cowboy (event 72, p0=12): brand count line ...` and `vendor: Mog Cowboy prize query 'Trade in for a prize?': row text and wait-for-advance order (synthetic provider)` (different, `yxn4.62`). Proposed (new): `Mog Cowboy award: option reported at the end of event 72`, `Mog Cowboy award: cards removed and prize given (synthetic)`.
Kuluu readiness: runs. Restore: `synAward` 0.

### Z8. Zone 261 Ceizak Battlegrounds, tier B, 10 min

Gap 556. Member `27.27`. Fixture `adoulin-nm-box-ceizak-5005`, actor 17846757 (`adoulin-nm-box`). The box sits at the origin. Pose G55, `!pos`, then `!exec GetNPCByID(17846757):setPos(<x>,<y>,<z>,0)` and `...:setStatus(0)` about 2.5 yalms from the character. Talk (event 5005); capture the opening motion with `scripts/capture_windows.py` at 30 fps for 5 s on saved graphics. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
Only the opening motion is producible. Eligibility, key use, zone re-check and expiry need server rules; record `unpaired (not producible)` for them. Reuse rows: `content: Shami's Trove Crate (452) and Chest (453) Talk: chest-open animation, no dialogue, event ends (synthetic provider)` (style reference). Kuluu readiness: runs for the motion. Restore: `setStatus(xi.status.DISAPPEAR)`.

## 7. Flags: members and legs that cannot run, and recommendations

Do not create Beads from this sheet. The coordinator decides. Recommendations are listed after the table.

| Member or leg | Why | Blocking Bead |
| --- | --- | --- |
| `f6s0.27.8.5` race desk, events 427 to 450, race scene, results | Reference: no scripted `0x05C` replies, so only the unregistered paths run. Kuluu: opcode 0xBF width bug desynchronises event 427; no data source for 0x069; no decoder for 0x073 or 0x074 | `kuluu-next-f6s0.27.8.4` (reference overlay), `kuluu-next-f6s0.27.8.2` (VM width), `kuluu-next-f6s0.27.8.3` (data plugin) |
| `f6s0.27.7.9` chocobo care re-trial | Runs on `xi-trial` chars 9 and 10 (fixture memory 2026-12-02-survey-e1c4-zz33-fixture), not on the lock. Kuluu leg blocked by the naming list | `kuluu-next-f6s0.27.7.8` (in progress; merged `c1eefffa`, unverified) and `kuluu-next-f6s0.27.7.2` |
| `f6s0.27.13.6` second Venture Roll zone | Only Lower Jeuno has an overlay. Tables exist in 8 more zones (Nashmau 16994428, Southern San d'Oria 17719608, Northern San d'Oria 17723656, Port Bastok 17744041 and 17744042, Windurst Waters 17752341, Windurst Woods 17764597, Upper Jeuno 17776824, Port Jeuno 17784963) | Fixture gap; no Bead. See recommendation 1 |
| `f6s0.27.13.5` and `27.13.6` Kuluu seat names and clock | s2c 0x05D string slots and the 0xB4 timer window do not exist in Kuluu | `kuluu-next-f6s0.27.13.2`, `kuluu-next-f6s0.27.13.4` |
| Gap 608 Greyson non-zero params | Fixture `greyson-talk-20082-20085` sends all-zero params (its Lua file steps four events with 8 zero params). The voucher and orb parameter layout is not decoded; `aman-trove-research-20261202.md` says "No Greyson script" | No Bead. See recommendation 2 |
| Gap 471 Hot and Cold dig | Overlay is menus only (events 546 to 550). No marker, dig feedback or hunt ending | No Bead. See recommendation 3 |
| `f6s0.28.14.1` part 2 Kuluu quantity entry (gap 394) | Kuluu has no number input (opcode 0x71 prompt). Segment balance row needs `27.10.1` | `kuluu-next-yxn4.7`, `kuluu-next-f6s0.27.10.1` |
| `f6s0.27.17.2` Kuluu Dremi leg | Dremi has no nameplate and `/target` skips it in Kuluu. Earlier holds reached the menus (method not recorded) | `kuluu-next-n2df.17` (open) |
| `f6s0.27.27` reward box eligibility and expiry | Not producible by an overlay (server rule); only the opening motion runs | None; record `unpaired (not producible)` |

Kuluu event-menu defects (state at 2026-12-03):

| Bead | State | What it means for this hold |
| --- | --- | --- |
| `kuluu-next-yxn4.69` raw row ids with blank rows (P1) | Landed in `79d73375` (an ancestor of HEAD `0384762f`); Bead still open for the paired re-trial. Shabi menu 12784 matched for visible behaviour (w30). | Z7.4 is the option-id check. No Kuluu leg blocked |
| `kuluu-next-yxn4.70` no split on the `{Num:7}` parameter byte (P1) | Landed in the same commit; Bead still open. The Erudite list with 12 rows matched (w44, `erudite-prize-list-num7`). The Dremi vorseal menu 7587 `Next page` row is not yet re-trialed | E1.3 and Z10.2 are the re-trial. No Kuluu leg blocked |
| `kuluu-next-yxn4.82` standard bottom-left menu with 3 rows and a scroll bar (P2) | Not landed. Kuluu draws titled centred windows for Dremi, Erudite and Rendezvous menus | Expect `different` in E1.3, Z10.2, Z10.3, Z7.1. Not a blocker; each row cites it |

Recommendations (no Bead created):

1. Fixture: a second Venture Roll overlay that mounts the same `Game_Table.lua` on another zone's table script (for example `Southern_San_dOria/npcs/Game_Table.lua`, actor 17719608, event 873, fee message ids 6441 and 6444). It unblocks the second-zone part of `27.13.6`.
2. Evidence: decode the Greyson event parameters for 20082 to 20085 from the zone 245 event DAT (`scripts/event_dat_blocks.py`), then add a preset to `greyson-talk-20082-20085`. It unblocks gap 608.
3. Evidence: a research Bead for the Hot and Cold dig flow on the pinned client (events after 550, the marker packet, distance lines), and a provider route for it. Without it gap 471 stays partial.
4. Bookkeeping: gap 394 has owner `f6s0.27.10`, which is not a member of this bundle. Track it (`bd dep add kuluu-next-9mxi kuluu-next-f6s0.27.10 -t tracks`) or repoint the gap.
5. Bookkeeping: `f6s0.27.7.9` and `f6s0.27.15.2` do not need this lock. Untrack them or note that they run elsewhere.
6. Registry: `smithy-moogle-talk-1057` carries `lock_bundle` `kuluu-next-57fz` while gap 734 needs this bundle. Align one of them.

## 8. After the hold (P9)

1. Stop both clients with `/shutdown`; confirm with `ps -p <pid>`. Never `pkill -f`.
2. Cleanup lines in the clients while still logged in: G10 (`!synvalentione off`); reset each selector named in section 6 to 0.
3. `python3 scripts/synthetic_provider.py lock release`. Confirm the baseline checksum is verified. The release resets the database (item flags, inventory, `char_points`, `char_vars`, ages) and removes the overlays.
4. `python3 scripts/lease.py release <lease>` for each lease (the pair, the reference port, the key-drive port). Never `--all`.
5. Write `docs/lock-bundle-9mxi-paired-observations-<date>.json`: per gap, status, reason class (`needs-fix`, `intentional`, `undecided`) and evidence paths. Include host, game hash, reference commit, Kuluu commit and executable SHA, effective settings, and the label `synthetic provider (not LSB-produced behaviour)`.
6. Comment the result path on `kuluu-next-9mxi` and on each member Bead that ran (`27.13.6`, `27.8.5`, `27.19`, `27.78`, `27.14`, `27.1.1`, `27.18.2`, `27.17.2`, `28.14.1`, `28.17.1`, `w7m7`, `28.22`, `28.18`, `27.31`, `28.15`, `27.4`, `27.27`). The acceptance criteria of the bundle (two overlays paired in one hold, overlays unmounted, release checksum verified) are met by any two completed blocks plus this step.

## 9. Minutes

| Block | Minutes | Notes |
| --- | --- | --- |
| P0 Before the hold: build, checks, leases, lock, map restarts, staging SQL, launch | 40 | Includes the second map restart for the trophy SQL |
| Z1 Zone 230: Erudite 20, Valentine 10, Gobbie Mystrix 12 | 42 | Gaps 570, 619, 431. Optional title NPC 6 |
| Z2 Zone 234 Keturah | 8 | Gap 471, menus only |
| Z3 Zone 236 Ancestry Moogle | 15 | Gap 586 |
| Z4 Zone 237 Smithy Moogle | 15 | Gap 734 |
| Z5 Zone 245: Venture Roll 35, Stinknix 12 | 47 | Gaps 411, 562 |
| Z6 Zone 247 Rabao | 12 | Gap 394 |
| Z7 Zone 256 Shabi | 15 | Gap 555 |
| Z9 Zone 288 Geas Fete | 30 | Gap 467 |
| Z10 Zones 289 and 291 Vorseal | 43 | Gap 468 |
| Z11 Zone 70: Alangriche 20, Michaela 15 | 35 | Gaps 151, 519. Optional chocobet 10 |
| Z12 Zone 100 Mog Cowboy | 10 | Gap 572 |
| Z8 Zone 261 (tier B) | 10 | Gap 556; run only with more than 60 min left |
| P9 Restore, release, record | 15 | |
| Total | 327 | 5 h 27 min of tier A (the 10-min Z8 and the 26 min of options are extra: 353 min with all). Request `--ttl 6h` |

Split into two holds when a 6 h lock is not free. Hold A (about 182 min): P0, Z1, Z2, Z3, Z4, Z5 (gaps 570, 619, 431, 471, 586, 734, 411, 562), P9. Hold B (about 210 min with Z8): P0, Z6, Z7, Z9, Z10, Z11, Z12, Z8, P9 (gaps 394, 555, 467, 468, 151, 519, 572, 556). Each hold runs its own P0 and P9.
Priority when time runs short (Kuluu leg runs, evidence new): Z5 Venture Roll, Z1 Erudite and Valentine, Z10, Z11 Michaela, Z9, Z3, Z4. Drop first: Z2, Z8, CB1, T1.

## 10. Refresh 2026-12-04 (survey-runsheet-w4, file-only; no client, lease or lock used)

This section overrides section 1 indices and section 3 server steps. Blocks Z1 to Z12 and the GM lines stay as written.
Gap indices below are positions on 2026-12-04. Re-derive them by scenario text.

Server. Run the bundle on its own local server, not on `server:lock`:

1. `python3 scripts/host_capacity.py` (a free paired slot) and `uptime`. Then `python3 scripts/synthetic_provider.py local any lock acquire --ttl 6h --note kuluu-next-9mxi`.
   Acquire stages every registry overlay itself, so the overlays are mounted at start. Read the printed slot and `--server-ports` values.
   The sheet's `lock acquire`, `docker compose -p xi-survey restart map` and `xi-survey` container names become `local N ...` and `xi-local-N`.
2. Replace each `synthetic_provider.py place|sql|creds|inject-command` with `synthetic_provider.py local N place|sql|creds|inject-command`.
3. Release: `python3 scripts/synthetic_provider.py local N lock release`. Fallback only when no host has a free slot: `lock acquire` on the shared lock.
4. Record `local server`, slot and host with the evidence, beside the synthetic label.

Open gaps that name this bundle in `needs` (14), with the sheet block that runs each:

| Idx | Scenario (exact) | Block | Note |
| --- | --- | --- | --- |
| 151 | National Chocobo Races: registration, Official Race and Private Race | Z11 | events 421 to 429, 450 unrun; leg blocked as in section 7 |
| 398 | Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray | Z6 | Amplifier use and line 7259 unrun (zone 298 instance; no provider, record not producible) |
| 436 | Gobbie Mystrix talk preset 7: inventory-full second line | Z1 G1 | recapture both clients after the continue marker and record the Kuluu text |
| 472 | Geas Fete: Grimslight admission, key-item costs, encounter start and bead rewards | Z9 | Affi, gfRefuse 2, rdS 1 and Currencies 2 unrun (mixed2 w56 note) |
| 473 | Escha Ru’Aun Vorseal eligibility, purchase, activation and reactivation | Z10 | Kuluu leg needs `n2df.17` |
| 476 | Chocobo Hot and Cold: field marker, distance-based dig feedback and hunt ending | Z2, plus new leg Z2b | Z2 Keturah menus are scored. The field fixture `hotcold-field-jugner-901` now exists (zone 104, event 901, dig lines 8647-8657). Section 7 item "overlay is menus only" is obsolete. Run it in Z2b: `!zone 104` after Z2 |
| 524 | Chocobo Racing: combine same-type race trophies into one display | Z11 | `michaela-trophy-trade-staging`; steps in `docs/lock-fixtures-survey-5ef9-w13-20261203.md` section 3 |
| 562 | Orvail Box Key: purchase and one-per-hour refusal | Z7 | purchase paired; run the refusal only |
| 563 | Adoulin notorious monsters: reward-box eligibility, opening and expiry | Z8 (tier B) | server rule, record `unpaired (not producible)` for eligibility and expiry |
| 579 | Mog Cowboy: exchange bovine brands for rewards | Z12 | prize selection and award not producible; actor 17187573 is an ordinary Moogle |
| 593 | Ancestry Moogle: inspect equipment affected by a gender change | Z3 | item list 12258 to 12261 needs the list reply; trade-flow part (891) is scored |
| 615 | Greyson: voucher and orb exchange menu with non-zero event params | Z5 | section 7 flag is obsolete: `greyson-talk-20082-20085` has presets synS 1-6 (event 20084 p0 held, p1 bought this month, p2 gil; 20085 p0 total). Param table `docs/aman-trove-research-20261202.md` |
| 626 | Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them | Z1 | decorations scored (w41). Published NPCs were not visible from -150,-2,60. Use `!synvalentione on` then `dyn`; recapture. Fixture `valentione-spawn-230` is source-derived |
| 894 | Stinknix: Celestite event 20071 (synS 2) in Kuluu | Z5 | long cutscene; end with agent `end_event` in Kuluu and repeated `!pos` in the reference |

Scored since the sheet: 326 title NPC, 415 Venture Roll (was 411), 569 Stinknix stock (was 562), 577 Erudite (was 570; residual on `f6s0.28.17`: list layout only), 743 Smithy (was 734; Kuluu step 2 query frame unrun), 891 Ancestry trade flow. Strike them.
Gap 394 is now index 398. Its owner `f6s0.27.10` and the Rabao fixture stay in Z6. Gap 399 (Odyssey amplifier qualification) moved to `needs kuluu-next-jo28`.

Checker `python3 scripts/runsheet_check.py docs/lock-bundle-9mxi-runsheet-20261203.md kuluu-next-9mxi` (paths, Bead ids, registry fixtures, overlay files, open census gaps by text), run 2026-12-04: all 14 open gaps quoted;
all 56 registry fixtures with `lock_bundle` 9mxi have their overlay files; every Bead named exists. Two citations the checker flags are not errors: `mixed2-w38-796-536-409-791-792` is a lock note, not a fixture, and `scripts/zones/Rabao/npcs/qm5.lua` is a mount path. No `luac` on this host: run `luac -p` over the overlay files on a host that has it before the hold.
Fixture `smithy-moogle-talk-1057` carries `lock_bundle` `kuluu-next-57fz` while gap 743 needs this bundle. It is scored; no action.
