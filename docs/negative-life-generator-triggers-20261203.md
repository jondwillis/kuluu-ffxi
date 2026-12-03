# Negative-life generator triggers (dis1, b164)

Bead: kuluu-next-dwfc.5.17. Observer: survey-4ce9-w39. Game 30261102_0, reference pin 4cb22de.
Gap: "world-render: Negative-life particle generators end on their first update". Kuluu fix: kuluu-next-dwfc.5.3.
Method: static DAT scan and reference recomp reading. No live trace in this pass.
Scan outputs (ignored, not committed): `artifacts/survey-4ce9-w39/`.

## dis1: zone load, no action

- Location: `ROM/0/123.DAT` (file 206, North Gustaberg 106), chunk 0xc036a0, `f_gu/mode/taki/dis1`.
- Record: kind 0x22 (distortion), mesh `dist`, base (500.053, -1.736, 618.281).
  Flags 0x40001000: auto-run, not continuous. Attach mode 0. Window 0. Period 20 frames.
- Life is s16 -32748 (0x8014), bound 0. Siblings dis2..dis5 have life 20, so bit 15 looks like an authoring defect.
- `taki` here is a bonfire, not a waterfall. `mode/taki` holds the MMB `taki` and five bonfire sets.
  Set 1 is fir1, smf1, sma1, sef1, kas1, tkb1 and dis1. All are auto-run with attach mode 0.
- Trigger: the generator construct routine (0x10047ce0) starts an auto-run generator with attach mode 0, 14, 15 or 20.
  It skips one with a `weat` ancestor or an ancestor header bit 31. Neither applies: the ancestors carry 0x101.
- So dis1 starts when the zone DAT loads on zone entry. No scheduler, event or spell names dis1 in that file.
- Expected reference: bonfire 1 shows fire and smoke but no heat haze. Bonfires 2..5 show heat haze.
- Expected Kuluu now: elements accumulate at bonfire 1, one per 20 frames, each living about 32788 frames.

## b164: scheduler brmn, not sent by the trial server

- Location: `ROM3/0/8.DAT` (file 109, Pso'Xja 9), chunk 0x759d90, `d_ga/effe/brmn/b164`.
- Record: kind 0x0B, mesh `crhn`, base (123.518, 13, -295). Flags 0x400: continuous, not auto-run.
  Attach mode 0. Period 198 frames. Life s16 -32268 (0x81F4), bound 50. brmn siblings have life 500.
- The other b164 records are positive: `brmp/b164` (mesh `blmp`, life 800), `bari/b164` and `bar2/b164` (life 12).
- Starter: scheduler `d_ga/effe/brmn/brmn` (0x76e8f0), particle stage 0x02, delay 0, duration 0.
- Retail starter of `brmn`: event DAT `ROM3/0/75.DAT`, block 13, actor 16814528 (0x010091C0), event 0 code path.
  Opcode 0x2D starts brmp, brmn and lirp together. The actor is blank, at (346.967, 0.007, -19.585).
- No retail server action for that event is known. The LSB trial server never starts it.
  LSB `afterZoneIn` sends only `entityVisualPacket('brmp')`, so b164 under brmn never runs by default.
- Route: `!entityvisual brmn` (permission 1) sends s2c 0x039 with nil actors.
  The reference looks up kind-7 `brmn` in the current map root and starts it (0x1009DD20, 0x1018B770).
  This is an LSB route, not a retail authority.
- Kuluu does not decode s2c 0x039 yet (kuluu-next-fk50.111). The b164 pair needs that decoder first.

## Paired routes

Server xi-trial, baseline profile, default settings. No world-state commands.

1. dis1. `!pos 500 -2 618 106`. Step back about 5 yalms and turn the camera onto the bonfire at (500.05, 0.06, 618.28).
   Capture frames at 0, 10 and 60 s in both clients with the same camera.
   Control: `!pos 180 2 255 106` and face bonfire 2 at (180.30, 2.10, 257.84). dis2 must show heat haze in both clients.
   Expected: no haze at bonfire 1 in the reference; Kuluu shows growing haze until dwfc.5.3 lands.
2. b164 (after fk50.111). `!pos 123.5 16 -288 9` (floor near y 16), face (123.5, 13, -295). Send `!entityvisual brmn` in each client.
   Capture at 0, 10 and 60 s. brmp/b164 (mesh `blmp`) runs from zone-in in both clients at the same spot.
   Expected: no `crhn` elements in the reference; Kuluu accumulates `crhn` elements, one per 198 frames.

## Open questions

- Which retail server action plays actor 16814528 event 0 in Pso'Xja.
- Whether any code sets bit 31 of a directory header at run time. No such write was found; the dis1 trial settles it.
