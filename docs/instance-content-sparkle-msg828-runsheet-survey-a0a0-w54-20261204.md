# Runsheet: basic message 828 and sparkle effect toggles (group trial-instance-content)

Author: survey-a0a0-w54, 2026-12-04. Label: local lock-server copy, synthetic provider (not LSB-produced behaviour).
Gaps: kuluu-next-f6s0.27.70.5 (Basic message 828 after an alter ego point spend), kuluu-next-fk50.46.3 (Gathering sparkle models).
Research: docs/sysmes-7f-b7-research-20261202.md, docs/lock-bundle-ak76-paired-observations-20261204-w29.json, docs/fellow-marker-lock-paired-observations-zz73-20261202.json.

## Steps

1. `python3 scripts/hub_push.py --sync`, then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.27.70.5` (slot 2).
2. Lease the pair ports, write `local 2 creds`, launch both clients with `--server-ports 57451,57450,57021` (Kuluu adds 57022).
3. Message 828: `!exec player:messageBasic(828, 8, 4)` on each client, fp_cat menu closed. Expect reference to drop the line (table null, Q1). Then `!exec player:messageBasic(824, 0, 50)` as control.
4. Sparkle, zone 37: `!zone 37`, `!pos 588 0.5 57.5 37`, face (590,62). Fixtures `marker-gate-0x00e-std-2423-s0`, `sparkle-0x00e-2423-sub1`, `marker-gate-0x00e-std-2423-s3`, `marker-gate-0x00e-std-2423-s0`, `sparkle-0x00e-despawn`. Render per observer, shots 3 s and 8 s after each.
5. Shut down both clients, `local 2 lock release`, release every lease.
