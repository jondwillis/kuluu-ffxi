# Local-server hold run sheet: auto-attack swing duration and clear-weather La Theine pond

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-a0a0-w84, 2026-12-04. Local ephemeral server (`local any lock acquire`), one paired account pair, one Funguar via GM command.
Labels: `synthetic provider (not LSB-produced behaviour)` for packets; `lock server GM command` for `!mobhere` and `!setweather`.
Pins: reference `4cb22de1` (baseline), game `30261102_0`. Kuluu: `target/debug/kuluu` as built (SHA-256 recorded at run time).
Bundle: `kuluu-next-dwfc.4.15` (leg S, swing) and `kuluu-next-fk50.15.3` (leg P, clear pond). Related: `kuluu-next-dwfc.4`, `kuluu-next-yzry`.
Recipe base: [yzry run sheet](lock-bundle-yzry-runsheet-20261204.md) Y4 and [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md) sections 3 and 9.

## 1. Order

1. `python3 scripts/hub_push.py --sync`; `ioreg` unlock check; `python3 scripts/wait_for.py --timeout 1200 --cmd` on 1-min load under 6 before each capture. Record load per capture.
2. `python3 scripts/lease.py acquire --pool pair`, one reference control port, one key-drive port.
3. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 2h --note dwfc415-fk5015`. Note slot N and ports.
4. Offline: `local N sql "SELECT charid,charname,pos_zone,pos_x,pos_y,pos_z,mjob,mlvl FROM chars WHERE charname IN (...)"` to the artifacts chars-before dump. Restore with UPDATE only.
5. `local N creds <login>.json build/synthetic-provider/creds/<role>.json` for both characters.
6. Leg P first (no mob): both clients at Zone 102 rim pose, `!setweather 0` on the local server, then `!pos -30 17.7 105 102`.
7. Leg S: West Ronfaure (zone 100), `!mobhere` a weak mob, engage, capture at 30 fps with a visible Kuluu window. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
8. `local N lock release`; release leases; stop own PIDs only.

## 2. Commands

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| P1 | `!setweather 0` | 14 | Clear weather (leg P). Check the HUD in both clients |
| P2 | `!pos -30 17.7 105 102` | 22 | Rim pose; after the zone reload wait 12 s, send once more in-zone |
| S1 | `!setplayerlevel 99` | 18 | Level 99 (restore from chars-before) |
| S2 | `!pos -252 -34 -57 100` | 22 | West Ronfaure, Tunnel Worm area |
| S3 | `!mobhere <id>` or `!spawnmob <id>` | under 40 | Weak mob next to the player; id from `local N sql` on mob_groups |
| S4 | `/targetnpc` or Tab at 5 yalms | n/a | Selects nothing inside about 3 yalms |
| S5 | `/attack` | n/a | Engage in both clients |

GM lines are 2 s or more apart, one sender at a time. Every spawn is nil-checked: read the mob id back from the chat log or `world_input` before the next line.

## 3. Capture

- Reference: `capture_windows.py ref=pid:<ref> --fps 30 --seconds 12 --scale 0.5`; Kuluu: `kuluu=pid:<kuluu>` with the window visible (not occluded), `KULUU_UNFOCUSED_CONTINUOUS=1`, saved graphics profile. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
- Swing: from frame timestamps, the first frame whose attack pose differs to the last before return to the idle pose, for one swing (at00). Report fps achieved, load, and per-client mean over at least 3 swings.
- Pond: single burst at the rim pose, camera pitch -0.35, same Vana time (read the HUD clock), basin crop mean RGB, as in `docs/world-zones-pond-rain-paired-observations-survey-solo-w3-20261204.json`.
- Row for the rain half is already matched (survey-solo-w3). The residual is clear weather only.

## 4. After

`local N lock release`; lease release for each lease; write a paired-observations JSON in docs.
