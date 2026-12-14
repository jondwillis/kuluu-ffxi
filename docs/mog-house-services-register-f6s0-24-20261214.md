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
