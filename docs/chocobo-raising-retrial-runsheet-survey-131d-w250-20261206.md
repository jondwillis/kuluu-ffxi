# Chocobo raising and monster rearing: paired re-trial runsheet

Author: survey-131d-w250, 2026-12-06. File-only preparation. No client, server or lease was used.
Beads: `kuluu-next-f6s0.27.7.9` (re-trial owner), `.27.7.8` (naming), `.27.7.4` (0xAA), `.30.6.2` (0x83), `kuluu-next-f6s0.18.61` (Chacharoon hold).
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`. Kuluu: baseline menu profile.
Run section 1 first. Sections 2 to 4 reuse its fixture. Section 5 is a separate pair.

## 0. State at writing, and what each gap needs

| Gap (activities.json) | `needs` today | Real remaining work |
| --- | --- | --- |
| condition, care plan and schedule windows | `.27.7.8` | Naming now matches ([w240 pair](pair-batch-impl-pair-w240-paired-observations-20261206.json) scenario 1). No code blocker. Needs the Kuluu half of condition 251, care 243/242 and schedule 250-254 |
| give-up and retire choices | `.27.7.8` | Same. Give-up 11255-11259 has a reference half only. Retire 11273 is unobserved on both sides |
| report clock and menu cursor memory | `.27.7.8` | Cursor memory: Kuluu half plus the unverified reference half after Go forward |
| report scene clock hour (event 823) | `.27.7.4` | `0xAA` is in (e09a2611). `0x83` is missing (`.30.6.2`). Without it, `0xAA` reads a stale value. Lighting needs a clock readback inside the event |
| Monster rearing | `.18.61` | Participant load gate is in (ee0e05305). Hold is too short in Kuluu. Growth and creature effects are not producible |

Census proposal: repoint the first three `needs` to `kuluu-next-f6s0.27.7.9`. `.27.7.8` has met its acceptance and should close.

## 1. Common method and fixture

| Item | Value |
| --- | --- |
| Gate | `python3 scripts/host_capacity.py reserve --actor <actor> --pair`. Exit 75 means queue. Then `python3 scripts/hub_push.py --sync` |
| Server | Local lock slot (synthetic provider, not LSB-produced beyond stock scripts). Lease with `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.27.7.9`. Stop on `held by` |
| Clients | `scripts/run-reference.py` and `scripts/run-client.py --menu-profile baseline`, one leased character per side |
| Driver | `python3 scripts/pair_drive.py`; scratch under `build/<actor>/` |
| Fixture | Recipe `chocobo-raising-forget` in [trial-staging-recipes](trial-staging-recipes-20261201.json). Dump the 32 character tables first |
| Place | `!gotoid 17719570` (Hantileon, zone 230). Egg 2312 in inventory (UPDATE `char_inventory` offline) |
| Hatch | Trade the egg: reference `scripts/reference_trade.py --index 274 --slot <slot>`; Kuluu agent `npc_trade offer`. Then `UPDATE char_chocobos SET created = created - interval 4 day` (w240 recipe). Same server row on both sides |
| Release | Stop clients by own PID. Kuluu cannot log out inside the trainer menu; use SIGTERM to its PID. Restore the dumps and check byte identity. Release lease and reservation |

Note (survey-131d-w250-v): recipe `chocobo-raising-forget` names server `xi-trial`; this runsheet uses a local lock slot, as impl-pair-w240 did for its hatch. Adapt the recipe SQL charid to the leased local characters. Section 4 overlaps bundle `kuluu-next-8nbt` (`!addtime` clock check, see `lock-8nbt-3dac-runsheet-survey-131d-w256-20261206.md`); run both in one lease if possible.

Never write a row as matched from one run. Every different row needs a reason class and a Bead.

## 2. Naming completion (regression check for `.27.7.8`)

Evidence: [w240 scenario 1](pair-batch-impl-pair-w240-paired-observations-20261206.json), [w17 spec](chocobo-naming-escape-logout-observations-20261205-w17.json), [w24 header](retrial-ec11-w24-chocobo-naming-wordlist-header-20261205.json).
Inputs: talk to Hantileon, `Hear the report?` then `Skip the report.`, Yes, Down x3 Enter (Name your chocobo), pick Ace then Air.
Expected, both sides: `Choose a word.(Ace)` with rows Ace, Air, Aki; `Ace Air? Yes!` and `On second thought...` with the cursor on the second row; `Your chocobo seems to like its new name!`.
In the word list: Escape has no effect; `/logout` prints `You cannot use that command at this time.`.
Pass: all lines equal. This pass lets `.27.7.8` close.

## 3. Condition, care, schedule, give-up, retire, cursor (`.27.7.9`)

Evidence (reference half, [paired observations](chocobo-raising-paired-observations-20261202.json), shots in the artifact set of that file):

| Flow | Messages | Reference shots | Kuluu half |
| --- | --- | --- | --- |
| Condition | 251 | k1-k16 | To record |
| Schedule | 10626, 10627, 10628, 10630; events 250-254 | s1-s9, plan-montage | To record |
| Care | 10685, 10686; events 243/242 | c1-c5, care-montage | To record |
| Give up | 11255-11259 | gu0-gu4 | To record |
| Retire | 11273 | none | Needs an older-stage chocobo; see below |
| Cursor after Go forward 1 unit | trainer menu | none | Kuluu resets; reference unknown |

Steps after naming completes, same order on both sides, capture at each menu open and each text page:
1. Ask about chocobo's condition. Record text and row order. Escape back.
2. Set up a care schedule. Set one plan of one day. Record 10626/10627, 10628, 10630.
3. Care for your chocobo, then Watch over the chocobo. Record 10685 and 10686.
4. Give up. Record 11255 to 11259 and choose No.
5. Cursor: open the trainer menu, move to row 4, pick Go forward 1 unit, and read the cursor row when the menu returns. Do it twice per side. Record the row index.
6. Retire: advance stages with Go forward until the retire row appears (the reference debug query `Move time forward (1-255)` takes 200-255 for a hatch; use further forwards for later stages). If the row never shows in 20 forwards, record `unreachable` for both and keep the gap open.

Expected: row order and text equal. Cursor: the reference result decides; Kuluu-only reset is `undecided` until read.
Reason classes: a text or order difference is `needs-fix`. A chick model difference stays on its own row (`npc.json`, egg and chick scene model).

## 4. Report scene clock hour (event 823) (`.27.7.4`, `.30.6.2`)

Precondition: `0x83` landed (`kuluu-next-f6s0.30.6.2`). Without it, stop: the pair cannot pass.
Evidence so far: w240 scene luma 26.2 reference against 26.1 Kuluu at one hour. That does not test the hour.
Readback: reference `python3 scripts/reference_readback.py --port P --sun` gives `clock_override_ticks` (-1 means no hold). Kuluu needs the clock-hold readout of `kuluu-next-f6s0.27.7.12`.
Steps, per hour H in two hours that differ (for example 6 and 18):
1. On the lock server set the Vana'diel hour (`!addtime`), zone hop to settle. Check the HUD clock on both sides.
2. Talk to Hantileon with the hatched chocobo and choose a detailed report (event 823 or 248/246).
3. At the first scene line read the clock override on both sides. Capture frames at +1, +3 and +6 s.
4. Skip the report, wait for the scene end, read again.
Expected: during the scene the override equals hour H on both; after the scene it is released (-1). Scene brightness differs between H = 6 and H = 18 on both sides, with the same sign.
Fail: Kuluu holds the authored hour or a stale one. Then file the difference as `needs-fix` against `.30.6.2` or `.27.7.4`.

## 5. Monster rearing, Chacharoon result scenes (`kuluu-next-f6s0.18.61`)

Evidence: [lock bundle w15](lock-bundle-survey-131d-r6-paired-observations-20261205-survey-131d-w15.json) (fixture `mog-garden-chacharoon-1075`, presets 6-18, tap files `build/survey-131d-w15/R/tap<N>.json`), [load-gate static research](event-participant-load-gate-static-research-20261207.json), [w246 pair](event-gate-and-michaela-trade-paired-impl-pair-w246-20261206.json).
Fixture: `python3 scripts/synthetic_provider.py place <char> mog-garden-chacharoon-1075`. Zone 280 at `!pos -9 0.4 8`, then `!exec setStatus NORMAL` on 17924231 and 17924232 after every zone-in. Re-zone before each preset.
Inputs: Talk Chacharoon with `synS=N` for N in 6, 8, 15 (13 presets exist; these three bound the lengths). Set `KULUU_TRACE_OUT_IDS=0x016` on Kuluu.
Reference expected (w15): event status 4 from +0.2 to 0.5 s; no scene text until +30.7 to 32.0 s; participants 17924232 to 17924238 first arrive one per 0.4 s from +27.7 to 31.3 s; the hold ends 0.6 to 0.8 s after 17924238.
Kuluu expected after the fix: the same c2s `0x016` order, one at a time, and first text inside the same window.
Known state (w246): the order matches; Kuluu first text came at +15.0, +20.2, +18.6 s. Reference took about 0.41 s per request and Kuluu answers took 0.1 to 0.4 s. Cause unverified.
Extra reading in this pair: tap the reference c2s and s2c datagram cadence during the hold (one datagram per request or per frame batch). Compare to Kuluu.
Second observation: the reference hides the Green Thumb Moogle from about +7 s until the scene ends. Record presence on both sides at +3, +10 and scene end.
Pass: first text in the reference window for all three presets, and the same `0x016` list. Growth and creature effects stay unproducible; record them as `not producible`, do not score them.

## 6. Result record

`docs/chocobo-raising-retrial-paired-<date>.json`: identity block (host, game, reference pin, Kuluu exe sha256 and commit, settings, server slot), one entry per section, frame hashes, restore check.
Score the activities gaps and the npc rows from it. Closing a Bead does not move a row; only the pair does.
