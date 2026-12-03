# Distance fade kill flag (sec3 0x2E bit 0): where it ships and what it does (static, 2026-12-03)

Survey worker: survey-f8a8-w87. Bead: `kuluu-next-dwfc.5.16` (gap "Particle distance fade (op 0x2E) with and without flag bit 0").
Mode: static research only. No client was launched. No lease or server lock was taken.

## Identity

- Game: retail install registered as `retail` in the Kuluu install registry, FFXiMain build 30261102_0.
- Reference: `reference/xi-on-anything/generated` (pin 4cb22de), `FFXiMain.unpacked.dll` for constants.
- LSB image `ghcr.io/landsandboat/server@sha256:3177d4f6…` read with a throwaway `docker run --rm` (no running container touched).
- Scratch scanners (not in Git): `killscan.py`, `pos.py`, `dumpgen.py`, `grid.py` in the w87 session scratchpad.
  The ffxi-dat examples `zone-generators` and `collision-triangles` gave positions and floors.

## Finding 1: no action plays file 693

- File id 693 is in `ROM9/VTABLE9.DAT` only (ROM byte 9). `ROM9/FTABLE9.DAT` maps it to `ROM9/6/116.DAT`.
- The file is a map model DAT, not an action effect DAT. Its tree is `e_ad` > `_593`, `mode` (MZB 0x1C, MMB 0x2E meshes:
  books, chests, desks, doors, lamps), `effe`, `weat` (indoor weather), `door`, `fser`. The `snd2` group holds sb01..sb04 and sg00..sg37.
- The client map loader converts a map number N to a file id: N + 100 below 600, else N + 83191.
  Evidence: four copies of the rule at VA 0x10179e0b, 0x10179f2d, 0x1017a36c and 0x1017a481 (callers f_10179d90, f_1017a360).
  So file 693 is map number 593. Checks: 615 → 83806 and 745 → 83936 match `ffxi-dat/src/zone_dat.rs`.
- Action effect files cannot reach 693. Spell = 0xAF0 + animation, ability = 0x113C + animation,
  item = 0x1330 + animation or 0xDCA5 + animation (`docs/effects-cutscene-trigger-map-static-research-20261202.md`).
- LSB never sends map number 593. `GetMogHouseModelID` (`src/map/packets/s2c/0x00a_login.cpp`) returns 199, 214, 219,
  256..258, 288..292, 615..618, 745, and 729 for the Feretory. No `!` command or mob skill reaches map 593.

## Finding 2: all 103 flag-set records are zone-static generators

Scan: every type 0x05 chunk in every ROM directory, sec3 op 0x2E with payload word 3 bit 0 set. Total 103, as FM-C2 counted.

| File id | Path | Zone or map | Group | Records | Near / far | Element life (frames) | sec1 0x0A cull max | Emission period |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 693 | ROM9/6/116 | map 593 (event-only Adoulin interior) | e_ad/effe/snd2 sb01..sg37 | 36 | 10 / 40 | 300 + rand(100) | 40 | 120 |
| 83918 | ROM/374/94 | zone 283 The Silver Knife | t_ad/effe/sd03 sb01..sg18 | 18 | 10 / 40 | 300 + rand(100) | 40 | 120 |
| 273 | ROM2/0/13 | zone 173 Korroloka Tunnel | d_co/effe/smks sk03..sk39 | 37 | 8 / 12 (sk11 18 / 22) | 50 + rand(80) | 12 (sk11 22) | 20 |
| 281 | ROM2/12/115 | zone 181 The Celestial Nexus | d_be/effe 1rg1..1rg4 | 4 | 60..100 / 120 | 240 + rand(80) | 120 | 155 |
| 83926 | ROM/342/73 | zone 291 Reisenjima | f_hi/effe/ridw rp01, rp51, rp52, rpd2 | 4 | 29.9 / 129.9 | 0 (singleton) | none | 1 |
| 350 | ROM2/0/25 | zone 250 Kazham | t_ka/effe/mado br00, br01 | 2 | 30 / 40 | 0 (singleton) | 40 (min 1.0 on br00) | 1 |
| 302 | ROM2/0/18 | zone 202 Cloister of Storms | d_ra/effe/crys pcb1 | 1 | 100 / 120 | 0 (singleton) | none | 1 |
| 177 | ROM4/0/30 | zone 77 Nyzul Isle | d_at/effe/ligh 1006 | 1 | 18 / 25 | 0 (singleton) | 25 | 1 |

- The sb/sg records in map 593 and zone 283 are the same lamp glow: billboard `lgw0`, auto-run (flags 0x1000).
  Map 593 places four lamps on x 0 at z 0.1, -12.0, -24.1, -35.2 (y -4.1). Zone 283 places two at (-40, -4.3, 31.9) and (-40, -5.5, 42.1).
- No flag-set record has a section 4 (element-die) script.
- The Kazham br00/br01 meshes (`ma01`, kind 0x0B) have a time-of-day alpha track `day0`: alpha 1 from about 19:20 to 05:05 Vana'diel time, 0 by day.
  Their neighbours br02..br45 have the same 0x2E 30 / 40 band with the flag clear.

## Finding 3: what the kill flag does

- The 0x2E updater (0x1004b052) sets the element's remaining-life float (+0x110) to 1.0 when alpha reaches 0 beyond far and bit 0 is set.
- The sec2 0x01 initializer (0x10051469) stores life = s16 at payload +0x1E plus rand(s16 at payload +0x20) in +0x110 and in the max-life float +0x114.
- The element idle (0x10044af7) skips the life countdown when max life (+0x114) is 0.0 (constant 0x1032a5d8 = 0.0).
  Otherwise it subtracts the frame step and expires the element at or below 1.0 (constant 0x1032a61c = 1.0).
- Result: the kill is a no-op for singleton (life 0) elements. Those hold at zero alpha, as Kuluu does now.
  It expires finite-life elements on the next frame. Those are the 95 records in map 593, zones 283, 173 and 181.
- Every finite-life record also has a sec1 0x0A emission cull at or beyond its far distance.
  Beyond far, both clients emit nothing new. The reference removes old elements at once; Kuluu keeps them at alpha 0 until their life ends.
- The only visible difference is on re-entry inside far before the old elements' life ends.
  Kuluu shows the held elements at once. The reference shows nothing until the next emission (up to 120 frames for lamps, 20 for smoke).
  The fade itself (alpha 1 at near, 0 at far, camera distance plus resource radius) is the same in both branches.

## Routes for gap 619

- Map 593 is not reachable on LSB. Zone 283 is too small: the room ends before 40 yalms (survey-f8a8-w48).
- R1 Korroloka Tunnel smoke sk06 (flag set, finite life). No clock or weather gate. Emitter at (-29.0, 0.95, -29.35).
  Floor (collision scan) about y 0.4 to 1.5 from x -30 to -55 along z -30 to -40.
  Start `!pos -31 1.2 -31 173`. Step west along z -35 to x -35, -40, -45, -50 (horizontal 8.2, 12.4, 17.0, 21.7 yalms).
  Face the emitter and record the camera eye each step. Expected: puffs full within 8 yalms of camera distance, fade to 12, none beyond, in both clients.
  Optional re-entry check: walk from 14 back to 10 yalms within about 2 s; the reference shows no puff for up to 20 frames, Kuluu shows aged puffs at once.
- R2 Kazham windows br00/br01 (flag set, singleton, kill is a no-op) beside br02/br03 (flag clear). Needs Vana'diel night (19:20 to 05:05).
  Emitters at (-3, -8, -99.5), (-3, -8, -104.5), (-3, -8, -109.5), (-3, -8, -114.5).
  The collision scan shows a floor at y -5.5 over x 0..30, z -80..-120 and lower ground at y -19..-23 west of x -10. Verify the pose with world input before stepping.
  Expected: all four windows fade alike between 30 and 40 yalms of camera distance and return on approach, in both clients.

## Reason classes

- Kill flag dropped for finite-life elements (Kuluu): `needs-fix`, owned by `kuluu-next-dwfc.5.5`. Visual impact is limited to the re-entry window above.
- Kill flag on singleton elements: no difference. Kuluu must not expire singletons when it adds the flag.
- Gap premise "the flag-set branch is in spell effect DATs": corrected. No action effect DAT carries the flag.
