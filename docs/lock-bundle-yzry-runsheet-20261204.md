# Lock hold run sheet: combat log mode, Curaga range and self knockback (bundle kuluu-next-yzry)

Author: survey-runsheet-w23, 2026-12-04. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)` for packets, and `lock server GM command` for `!mobskill` and `!mobhere`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`). Kuluu: any build at or after `a01b7b07`.
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to `docs/lock-bundle-yzry-paired-observations-<date>.json` and comment on each Bead below.
Shared steps come from the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md): section 3 (before the hold), section 4 (GM lines) and section 9 (after the hold).
Earlier recipe and evidence: `artifacts/lockhold-572a-20261201/README.md` (leg A there is the reference half of Y1).
Lock bundle: `kuluu-next-yzry`.

## 0. Summary

| Item | Value |
| --- | --- |
| Legs | Y1 Whirlwind colours, Y2 Curaga out of range, Y3 self knockback, Y4 swing duration (optional), Y5 K.O. sound (optional) |
| Party | Two characters per client pair (four characters), one party per side, West Ronfaure (zone 100) |
| Hold length | about 70 min plus 25 min optional. Request `--ttl 3h` |
| Local-server route | Preferred: `local any lock acquire`. Use the mini's `lock acquire` only when no host has a free paired slot |
| Missing tools | The knockback watcher `watch_a.py` of survey-485f-w66 is not in this checkout. It is optional (section 3); owner `kuluu-next-dwfc.7.7` |

## 1. Members and open census gaps

| Idx | Census scenario text (exact) | State today | Leg |
| --- | --- | --- | --- |
| 635 | Self knockback: movement lock and displacement on the knocked-back player | open; no Full-Force Blow seen in 7 min per client on xi-trial (w66) | Y3 |

Gap 635 is the only open gap whose `needs` is `kuluu-next-yzry`. Re-derive its index by text if the file moved.

| Member Bead | Leg | Acceptance in one line |
| --- | --- | --- |
| `kuluu-next-f6s0.19.2` | Y1 | Kuluu Whirlwind: skill line, self damage in mode 28, other member in mode 32 (reference: self red/pink, other white) |
| `kuluu-next-f6s0.19` | Y2 | Kuluu Curaga cast with a member truly out of range, and the reference with the same member |
| `kuluu-next-dwfc.7.7` | Y3 | Reference input lock duration and displacement; Kuluu comparison |
| `kuluu-next-dwfc.4.15` | Y4 | Swing animation start-to-end from at least 30 fps frames in both clients |
| `kuluu-next-zm81.6` | Y5 | K.O. cue timing from the confirmed state, level-up gain and pan |

## 2. Commands (local server)

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6); `python3 scripts/cargo.py build`. Record the commit and SHA-256 of `target/debug/kuluu`.
2. `python3 scripts/lease.py acquire --pool pair` twice (two pairs, four characters) and two key-drive ports. Stop on `held by`.
3. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note yzry`. Note slot N and the ports.
4. Offline staging: `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,pos_zone FROM chars WHERE charname IN (<names>)"` to `artifacts/<actor>/yzry/chars-before.txt`. Put all four characters in zone 100 by `local N sql` or `local N place`. Set WHM main job on the Curaga casters. Level 99 for Y1 and Y2, level 1 for Y3 (restore the saved level at the end; `chars-before.txt` has it).
5. `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/<role>.json` for each character.
6. Launch both pairs with the mixed2 section 3 step 8 command lines and its fixture corrections (omit `--server`; add `--reference-root reference/xi-on-anything`; set `FFXI_AGENT_LISTEN=/tmp/<actor>.sock`).
7. After the hold: `local N lock release`; release the leases; section 9 of mixed2.

## 3. Fixture and tool prerequisites

| Item | Needed by | Exists |
| --- | --- | --- |
| Registry fixtures | none: every leg uses GM commands, no packet fixture | not applicable |
| `!mobskill`, `!mobhere`, `!spawnmob`, `!hp`, `!immortal` GM commands | Y1, Y3, Y4, Y5 | yes, on the lock server only (not `xi-trial`) |
| `scripts/capture_windows.py` | Y3 video at 60 fps, Y4 | yes |
| `scripts/capture_keydrive.py` | Kuluu capture fallback (about 10 fps only) | yes |
| `scripts/burst_capture.py` | Y1, Y2 frames | yes |
| Knockback watcher that holds Up at the Full-Force Blow ready event (`watch_a.py`, survey-485f-w66) | Y3 optional | no in this checkout; the lock-server `!mobskill` removes the long wait, so key-drive by hand is enough. Owner `kuluu-next-dwfc.7.7` for any rewrite |
| Dense Kuluu capture of a small or visible window | Y4 | no tool of its own; use `capture_windows.py` with the Kuluu window visible. Owner `kuluu-next-dwfc.4.15` |

No new Bead is needed. No gap `needs` change is needed.

## 4. GM lines (all under 130 bytes, 3 s apart, one sender at a time)

| Id | Sender | Line | Bytes | Use |
| --- | --- | --- | --- | --- |
| G01 | each | `!setplayerlevel 99` | 18 | Level 99 (Y1, Y2) |
| Y-1 | each | `!setplayerlevel 1` | 18 | Level 1 (Y3) |
| Y-2 | each | `!zone 100` | 10 | West Ronfaure |
| Y-3 | each | `!pos -252 317 -57 100` | 22 | Tunnel Worm area; send twice, the second after 3 s |
| Y-4 | one | `!mobskill 463 17187108` | 23 | Whirlwind on the Forest Hare; verify the live id first |
| G31 | one | `!mobskill 424 17186834` | 22 | Full-Force Blow on the Tunnel Worm; verify the live id first |
| G35 | each | `!immortal` | 9 | Clear the GM target first; it acts on the current target |
| Y-5 | one | `!hp 0` | 6 | Y5 only, after the K.O. state anchor is read |

## 5. Ordered legs

Order: Y1 then Y2 (same zone and party), Y3 (needs level 1 and a move), then optional Y4 and Y5.

### Y1 Whirlwind colours (`kuluu-next-f6s0.19.2`)

1. Party of two per side; both at level 99; both in zone 100 near the Forest Hare 17187108.
2. Engage the hare from the Kuluu character with the party member standing next to it.
3. Send Y-4 from the reference character (say line). Wait 3 s.
4. Capture the chat log of both members in both clients (`ref-aoe-log.json` form: line text and mode) and a screenshot per client.
5. Expected: three lines in order (readies, self damage mode 28, other member mode 32); compare colours with Config > Font Colors.
6. Repeat once with the roles swapped so each client sees self and other.

### Y2 Curaga out of range (`kuluu-next-f6s0.19`)

1. One member is a WHM, in party with the second member.
2. Move the second member more than 10 yalms away (position via `!pos`, second `!pos` after 3 s). Check the distance from the pose of both in `world_input` or the control-port status call.
3. Cast Curaga on the caster (Kuluu: spell menu; reference: same menu). Record the lines: "starts casting", "casts Curaga", "recovers N HP" and any line for the member out of range. Capture the party window HP of both members before and after.
4. Repeat once with the member inside range for the baseline difference (reference showed an extra "recovers 0 HP" line, mode 23).
5. Evidence: `artifacts/<actor>/yzry/Y2/{ref,kul}-curaga-oor.png`, chat logs.

### Y3 Self knockback (`kuluu-next-dwfc.7.7`, gap 635)

1. Y-1 on the four characters; Y-2; Y-3 twice. Clear the GM target, send G35 only when no target is set.
2. Engage the Tunnel Worm (id 17186834, verify live) from the character under test; clear the target again.
3. Hold the Up key on the character, then send G31 from the GM character (any other client). Hold through the shove.
4. Capture at 60 fps with `scripts/capture_windows.py` (saved graphics) and the position per frame (control-port status for the reference, agent `world_input` for Kuluu). Measure input lock duration and displacement.
5. Repeat on both clients. Alternative if the worm skill cannot be sent: skill 685 Sprout Spin on a Walking Sapling (zones 106 and 107).
6. Restore the saved level in cleanup from `chars-before.txt`.

### Y4 Swing duration (`kuluu-next-dwfc.4.15`, optional)

Spawn a weak mob with `!mobhere` or `!spawnmob`, engage in both clients at Isolated Minimum 30 FPS, capture 30 fps or more with `capture_windows.py` (Kuluu window visible, not occluded: occluded windows give dark frames). Measure one swing start to end.

### Y5 K.O. sound (`kuluu-next-zm81.6`, optional)

At level 1 near a mob: read the state anchor (HP 0 confirmed in `world_input` or status call), then log music 111 and the cue requests from that timestamp. Revive before the cue to test cancellation.

## 6. Evidence files

`docs/lock-bundle-yzry-paired-observations-<date>.json`, plus `artifacts/<actor>/yzry/<leg>/` with `ref-` and `kul-` prefixes and the chat logs. Record settings once: baseline profile, 1280x720, Isolated Minimum 30 FPS unless a leg says saved graphics; `local server` and the host.
Comment on each member Bead with a result or a `not run` line with its next check.
