# Mog House services register (kuluu-next-f6s0.24)

Actor implement-d933-w23, 2026-12-14. Pin feca21f0 and later pins as cited per source, baseline profile.
No new trial ran. Every scenario in the Bead design already has paired evidence or an open child that owns the trial.
This register ties each scenario to that evidence. Scorecard: `docs/parity-scorecard/mog-house.json`
(111 rows: 53 matched, 34 different, 24 missing at this date).

| Scenario | Outcome | Evidence | Owner of any difference |
|---|---|---|---|
| Moogle talk, first-level menu rows and help | matched | `docs/mog-house-services-observations.json`, `docs/mog-house-row-availability-observations.json`; scorecard rows citing f6s0.24 and f6s0.67 | Remodel row: f6s0.24.6 (missing) |
| Storage container list | matched (re-trial 2026-12-08) | `docs/mog-house-storage-paired-observations-20261201.json`; 15-row list, same order and dim state | none |
| Move item to Mog Safe and back | matched; order and quantity step differ | `docs/mogsafe-transfers-survey-8d0c-w76-20261208.json`; fixture restore recorded there | f6s0.24.1.4 (quantity step), f6s0.24.1.5 (row order, needs-fix), f6s0.24.1.3 (Commands box) |
| Mog Locker | matched (unleased refusal, Locker 0/0, leased 0/30) | closed smjg.8; scorecard rows citing smjg.8 | smjg.11 (chrome residue) |
| Layout: open, menu, view from above | matched | scorecard rows citing f6s0.24 and f6s0.67 | none |
| Layout: place, move, remove furnishing | different or missing | f6s0.24 comments 2026-11-13 and 2026-11-14; scorecard rows citing f6s0.24.3 | f6s0.24.3, f6s0.24.3.2; f6s0.24.3.1 (placed furniture drawing) closed |
| Gardening: flowerpot view, plant seeds | missing | observed in the reference 2026-11-13; scorecard rows citing f6s0.24.4 | f6s0.24.4, f6s0.24.4.1 |
| Porter Moogle: slip purchase, deposit, retrieval | unverified | greeting and top menu matched earlier; deposit and retrieval never run. Setup failure notes in f6s0.24.10 | f6s0.24.10 owns the trial |
| Exit door: name, target box, confirm, menu exit | different | scorecard rows citing f6s0.24.5; w12 notes in the Bead comments | f6s0.24.5, f6s0.24.14, f6s0.24.22 (visitor) |
| Mog Garden, Nomad Moogle, visitor permissions | unverified | census leads in the Bead notes | f6s0.24.15, f6s0.24.8, f6s0.24.17, f6s0.24.18, f6s0.24.19, f6s0.24.20 |

## Decisions

- No difference lacks a Bead. Each different or missing scenario above names an open child with design and acceptance.
- Porter Moogle is the only Bead scenario without paired deposit evidence. Its fixture needs a leased level-eligible
  character, a gil budget, and a walk-in to zone 231, which the child already specifies.
  Running it here would duplicate f6s0.24.10, so it stays with that child.
- Fixture restore and client shutdown: no character or client was touched in this pass. Earlier restores are recorded
  in the cited files and in the Bead notes (survey-e1c4-zz39, w74/w76).

## Update 2026-12-28 (implement-5f9d-w44 paired trial)

Fresh paired trial: reference pin 4cb22de1 baseline (game 30261102_0, 1280x720, 15 FPS) against Kuluu 53b383361 baseline menu profile, shared xi-trial, own Mog House 1F (chars Trialyr 88 / Trialyk 89), then Northern San d'Oria zone 231 for the Porter Moogle.
Record: `docs/mog-house-services-observations-implement-5f9d-w44-20261228.json`. Check: `docs/landed-checks-implement-5f9d-w44-20261228.json`. Frames: `artifacts/implement-5f9d-w44/{mog,porter}/`.

| Scenario | Outcome | Frames | Owner of any difference |
|---|---|---|---|
| Moogle menu (myroom rows and help) | matched | `mog/02_moogle_menu_{ref,kuluu}.png` | none |
| Mog Locker without a lease; with unlockMogLocker | matched (server refuses even with lease; bag contents unreachable) | `mog/05_locker_refused_*`, `mog/06_locker_leased_*` | none |
| Storage: Mog Safe view, deposit Hume Slacks, withdraw it | different (list scroll offset only) | `mog/07_mogsafe_view_*` to `mog/12_move_withdrawn_settled_*` | kuluu-next-f6s0.24.52 |
| Layout: open, chooser, list, placement grid, rejected cells, place Maple Table, placed-item menu, exit | matched | `mog/14_layout_view_*` to `mog/32_layout_placed2_*`, `mog/38_after_layout_exit_*` | kuluu-next-f6s0.24.51 (chase distance 4.0 after exit; reference standoff has no readback) |
| Layout: Remove placed Maple Table | different (camera ease only) | `mog/36_layout_removed_ok_*`, `mog/37_layout_removed_settled_kuluu.png` | kuluu-next-f6s0.24.53 |
| Gardening: chooser, pot list and camera, pot menu, seed list, sow, result line | matched | `mog/39_garden_chooser_*` to `mog/44_garden_seedlist_*`, `mog/47_garden_sown_*` | none |
| Gardening: Sow seeds? question | different (empty Help bar) | `mog/45_garden_sow_confirm_*` | kuluu-next-f6s0.24.54 |
| Porter Moogle: greeting, root menu, buy slip 01, deposit Ares' Mask, stored-slip menu, retrieve list and retrieval | matched | `porter/01_porter_greeting_*` to `porter/18_retrieve_select_*` | none |

Not observed in this pass: Mog Locker bag contents, Mog Safe 2, 2F room, Gardening Feed Crystal / Empty Pot / Dry Flowers / Harvest question frames, Layout Remove All Yes branch and mannequin flow.
Open children after this pass: kuluu-next-f6s0.24.29 (gardening plugin ownership), .31 (mature flowerpot glow), .51 (chase distance after Layout), .15.3 (Mog Garden event VM), and the new .52, .53, .54.
Fixture restore: `build/implement-5f9d-w44/restore.sql`; re-dump compared row by row with `before.sql`, 0 differences. Clients stopped with `scripts/stop_client.py`; sessions clear.
