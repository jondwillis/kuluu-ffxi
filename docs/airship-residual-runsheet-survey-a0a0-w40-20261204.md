# Airship residual run sheet (kuluu-next-f6s0.30.6.1)

Author: survey-a0a0-w40, 2026-12-04. Bundle: `kuluu-next-vw15`. Parent: `kuluu-next-f6s0.30.6`.
Spec: [airship attendant research](airship-attendant-research-20261202.md). Earlier pairs: [w37 observations](transport-paired-observations-survey-a0a0-w37-20261204.json).
Drivers: `artifacts/airship-w37/keep/` (`drv.py`, `run1.py`, `run2.py`).
Results carry the label `lock server GM command` for `!addtime`.

## Scope

1. San d'Oria Louis and Nazar, Kazham Majjih and Shey (0x83 clock): zone in after `!addtime`, then talk in both clients.
2. Bastok Bruno and Windurst Martin: talk at the phases of the w37 Bodaway and Kameel samples.
3. Exact edge seconds A and D at Bastok (`30`, `173`) and Windurst (`689`, `828`).
4. No-zone-change diagnostic at Louis and Majjih, Bastok as control.

## Steps

1. `python3 scripts/hub_push.py --sync`, then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.30.6.1`.
2. Stage chars 9 and 10 by `local N sql` about 2 yalms either side of the NPC, on the local slot only.
3. Launch both clients through `scripts/run-reference.py` and `scripts/run-client.py`. Exit 75 means queued.
4. Run the drivers with `!addtime`, pacing GM lines 2 s apart, `!exec` lines under 130 bytes.
5. Stop clients by their own PID. Release the lock with `local N lock release` and the leases.
