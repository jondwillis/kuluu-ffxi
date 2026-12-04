# Lock hold run sheet: Temenos markers and remote FlammeFlg (bundle kuluu-next-ak76)

Author: survey-a0a0-w29, 2026-12-04. Label `synthetic provider (not LSB-produced behaviour)`.
Base: [run sheet 20261203](lock-bundle-ak76-runsheet-20261203.md), [w54](lock-bundle-ak76-paired-observations-20261203-w54.json), [w10](lock-bundle-ak76-c2s-paired-observations-20261204-w10.json).
Local lock server, one hold of about 60 min. Blocks run in this order: B3 then B4.

## Members chosen

| Gap | Block | State |
| --- | --- | --- |
| Ballista: remote FlammeFlg glyph on a 0x067/0x068 fixture (C1.4) | B3 zone 104, `f6s0.27.2.20` | READY |
| Temenos Limbus: ??? marker models 2424 and 2422 and the 2423 to 2424 in-place change | B4 zone 37, `fk50.46.1` | READY, camera facing the marker at close range |

## Not run in this hold

- Ballista/Conflict match: Petra, Gate Breach, chevrons and results: only the C1.4 residual runs.
- s2c 0x00E name variants: 0x01 marker at 0x34 renaming a static NPC, a readable-name control and a DAT-record NPC with a differing packet name: no variant fixtures exist.
- Look change from an s2c 0x00E with only SendFlg 0x01 set: spawn shimmer and model: needs a 30 fps fresh Kuluu leg (`kuluu-next-9kr3`).
- Network indicator: percentage reset on a zone-line walk: proxy block not run.

## B3 C1.4 (zone 104)

Fixtures `nameplate-0x00d-remote-alleg6-bi6`, `ballista-0x067-flammeflg-remote-set`, `ballista-0x067-flammeflg-remote-clear`.
`!zone 104`, `!pos -594 -7.76 -442 104`, `!setallegiance 3 <name>` on both. Render per observer with live ids.
Inject bi6, expect glyph 0xA3. Inject remote-set with the remote ActIndex and ServerId, expect 0xA5. Inject remote-clear. Crop the plate each time.
Restore: `!setallegiance 1 <name>` on both.

## B4 Temenos (zone 37)

Fixtures `marker-gate-0x00e-std-2423-s0`, `sparkle-0x00e-2424-s0`, `sparkle-0x00e-2422-s0`, `sparkle-0x00e-2423-anim1`, `sparkle-0x00e-despawn`.
`!zone 37`, `!pos 588 0.5 57.5 37`, face (590,62) at close range. Spawn 2423, then inject 2424 and 2422 in place. Capture at 3 s and 8 s. Then anim1, then despawn.
