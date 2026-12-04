# Run sheet: Vana'Bout personal reward selection, Coordinator Moogle event 404 (Bead kuluu-next-f6s0.21.4)

Author: survey-a0a0-w52, 2026-12-04. Label `synthetic provider (not LSB-produced behaviour)`.
Base: [w46 run sheet](lock-bundle-ak76-runsheet-vanabout-20261204-w46.md), [research](vanabout-research-20261202.md), fixture `coordinator-moogle-talk-404` (bundle `kuluu-next-57fz`, closed).
Local server slot 1, characters Surveythrr (reference) and Surveythrn (Kuluu), one GM line per step, 2 s or more apart.
Scored gap: quests-roe: Vana’Bout: personal reward selection (Coordinator Moogle event 404).

## Cases

| Id | Case | Fixture | Expected (static, unobserved) |
| --- | --- | --- | --- |
| C0 | Talk 1 menu, p0 1029 | `coordinator-moogle-talk-404` | 8405 round 5 line, 8408 menu |
| C1 | Choose Check or Receive personal rewards | same | 8416 tier list (Limit, Gold, Silver, Back) or a refusal text |
| C2 | Probe p0 with count in bits 16-31 (plaudits 789) via synE and synP0 | same, `!exec` override | tier rows with plaudit thresholds, rcvd and unav marks |
| C3 | Pick a tier row, then a reward row and Yes or No | same | 8418 list, 8421-8428 confirms |

Not run: overall reward claim (paired, `kuluu-next-f6s0.27.32`), plaudit rankings. Not run (other bundle members): Ballista/Conflict match: Petra, Gate Breach, chevrons and results; s2c 0x00E name variants residual: rule C and B long-name field at 0x44; Network indicator: percentage reset on a zone-line walk.

## Steps

1. Setup: `python3 scripts/hub_push.py --sync`; `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.21.4`. Launch both through the gated runners (exit 75 means queued). Stop at the first setup failure.
2. `local 1 place Surveythrr coordinator-moogle-talk-404` and the same for Surveythrn, both offline.
3. Reference: `run-reference.py --reference-profile baseline --accept-agreement` with `--server-ports 57441,57440,57011`. Kuluu: `run-client.py --menu-profile baseline --graphics-profile saved` with `--server-ports 57441,57440,57011,57012`.
4. `!exec GetNPCByID(17797321):setStatus(0)`, then Talk on both. Run C0 to C3. Capture screenshots through the control port and key-drive.
5. Cleanup: stop clients by PID, `local 1 lock release`, release leases.
