# La Theine waterfall spray (effe/wata): emission gate (static, 2026-12-03)

Survey worker: survey-4ce9-w25. Bead: `kuluu-next-sgqb` (gap 619 "La Theine waterfall spray (effe/wata) sway", runsheet block B15).
Mode: static research only. No client was launched. No lease or server lock was taken.

## Identity

- Game: retail install `build/game-installs/30261102_0`, FFXiMain build 30261102_0.
- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` (`git ls-tree HEAD reference/xi-on-anything`).
  Recomp functions are in `generated/all/funcs_004.c`.
- Zone 102 La Theine Plateau: file id 202, `ROM/0/115.DAT`, sha256 `63a7f2474ec5c0fae8eec34f2a5f5d37ef95d55b8dec33bc1e9f43f433e872e2`.
- Zone 102 event DAT: file id 5922, `ROM/20/39.DAT`, sha256 `1556c7b6019719b7496c4f5bccc83638fcd96f190efc597fc42fbe952f12ef0b`.
- Zone 191 Dangruf Wadi: file id 291, `ROM/0/52.DAT`, sha256 `01980b398442673af7ee11a683b131ee3941e9afd48f01fa49590aca3c4e79c3`.
- Zone 191 event DAT: file id 6011, `ROM/21/0.DAT`, sha256 `3a0f9c405e389285a4a11c687a8e467668e8a97e47d3e64e1d4aedcc67f2780b`.
- Trial server zone script (read only, not an authority): `server/scripts/zones/Dangruf_Wadi/Zone.lua` in the `xi-trial-map-1` container.
- Tools: ffxi-dat examples `zone-generators` and `zone-scheduler-stages`. Scratch chunk-tree and generator-header scripts (not in Git).
  Offsets below are absolute file offsets of the chunk header.

## Result

The wata spray has no time, weather, event, or scheduler gate.
Each generator is auto-run and emits whenever the camera eye is within 30 yalms of the generator.
Earlier trials (w15, w48, w58) most likely missed it because the effect is faint, small, and sparse.

Confidence: high for "no gate" (DAT records and recomp control flow agree). Medium for the visibility explanation.

## Finding 1: the wata records (ROM/0/115.DAT)

- `effe/wata` occurs twice with identical content. Directory 0xbc19d0 holds generators 0xbc19f0..0xbc4bf0 and keyframe `watb` 0xbc4df0.
  Directory 0xbc5790 holds generators 0xbc57b0..0xbc87b0 and keyframe `watb` 0xbc89b0.
- Generator offsets for the runsheet poses: wta2 0xbc3df0 / 0xbc65b0; wta4 0xbc39f0 / 0xbc69b0; wat7 0xbc35f0 / 0xbc6db0.
- Header for every wata generator:
  - flags (body 0x68) = 0x00001000: auto-run, count 0 (one element per emission), not continuous, not batched.
  - body 0x64 = 0 (no variance), body 0x66 = 0x31: one emission per 50 frames.
  - body 0x60 window = 0, body 0x6C = 0, attach mode 0.
  - No `weat` ancestor directory and no directory header bit 31.
- Section 1 holds one op, 0x0A (emission cull): max 30.0, min 0.0, flag 0 (do not unlink when out of range).
  There is no rate track (op 0x04) and no time-of-day op (0x60..0x66).
- Section 2:
  - Setup: billboard 0x0001, render state 0x0001, mesh `wat1`, kind 0x0E, life 400 frames, life variance 0.
  - Velocity (0.001, -0.015, 0.001) with variance (0.01, 0.002, 0.01). In y-down space the mist rises at about 0.9 yalm/s.
  - Op 0x1F sphere spread, oscillation ops 0x3D/0x3E/0x40 (the "sway").
  - Initial scale 0.02 plus a random 0..0.04. The `wat1` quad is ±2 by ±1.94, so one sprite is about 0.08..0.24 yalm wide.
  - Blend 0x44 (alpha). Colour bytes 76 62 80 00 (light grey).
  - Alpha track `watb`: keys (0, 0), (0.167, 0.24), (0.8125, 0.28), (1.0, about 0). Peak alpha is 0.28.
- Steady state: about 8 live elements per generator (400 / 50). The duplicate directory doubles this to about 16.

## Finding 2: nothing else starts or stops wata

- A byte search of `ROM/0/115.DAT` for `wata`, `wta*` and `wat*` finds only the generators and their directories.
  No scheduler (kind 0x07), keyframe, or weather chunk (kind 0x2F) names them.
- The other La Theine effects are separate: the `niji` rainbow schedulers (`effe/niji`, `door/_2u0/niji`), `weat/<tag>` time keys, and `ev01`.
- The zone event DAT `ROM/20/39.DAT` has no `wata`, `wta2`, `wta4`, `wat7` or `niji` bytes.

## Finding 3: recomp control flow

- Construct `f_10047ce0` (line 92248):
  - Special handling for a `~` name prefix, for an ancestor `weat` (0x74616577), for directory header bit 31, and for `dryw`/`dust`.
  - File id special cases 0xde35 and 0x147b7..0x147c4. File id 202 is not one of them.
  - At 0x10047f19..0x10047f56 an auto-run generator with attach mode 0, 14, 15 or 20 starts through 0x100531d0.
  - No branch reads the Vana'diel clock, the weather, or the zone id.
- Idle `f_100496f0` (line 103225):
  - It returns early only when object word +0xdc bit 1 is set. Construct zeroes that word.
  - Section 1 case 0x0A (0x100497ae..0x100498b7) gets the camera (0x10015250, field +0x44) and the generator position (0x10049520).
    It uses the zone draw distance (0x1018cec0 with argument 0) when max is 0.
  - Out of range, it skips the rest of the script for that tick. It stops the generator (0x10053890) only when flag bit 0 is set.
- So a wata generator never dies from the cull. It pauses while the camera eye is beyond 30 yalms and resumes inside that range.
- The rule agrees with `docs/actor-auto-run-generator-observations-20261129.json` for unattached auto-run generators.

## Ruled out

| Candidate gate | Evidence against |
| --- | --- |
| Vana'diel time | No 0x60..0x66 op, no rate track, no clock read in construct or idle |
| Weather | No `weat` ancestor; no weather chunk names wata; construct and idle do not read weather |
| Zone event | Event DAT 5922 has no wata bytes; no 0x038 visual names them |
| Scheduler | No scheduler in 115.DAT names wata; generators are auto-run with attach 0 |
| Distance | Gate exists: camera eye within 30 yalms. All three runsheet poses are about 8..10 yalms from their emitter |

## Staging values for block B15

- Vana'diel time: any. Prefer night (20:00..04:00) for contrast, but only when the clock already reads night.
  Do not run `!addtime` for B15: it shifts the clock for the rest of the hold.
- Weather: any id. Prefer 0 (none) or 1 (sunshine). If the zone shows rain (id 6 or 7), `!setweather 0` and zone in again.
  Rain is not a gate; it only hides the mist.
- Position: start at the wta4 base pose `!pos 379.45 51.86 294.24 102 139`. The emitter is at (369.794, 51.375, 296.825), about 10 yalms west.
  The mist rises from the pool, so the background is darker than at the ledge poses.
  Then the wta2 pose `!pos 364.07 67.65 306.87 102 11` (emitter (371.794, 67.375, 304.801)) and the wat7 pose `!pos 405.37 70.68 318.05 102 96` (emitter (398.297, 68.475, 310.983)).
- Camera: keep the camera eye within 25 yalms of the emitter. Pitch it toward the emitter. Wait 7 s after each camera step so that the 400-frame population fills.
- Capture: 30 fps for 10 s. Detect the mist by frame differencing in a crop around the emitter, not by a single screenshot.
  Expect about 8..16 small grey sprites that rise about 6 yalms over their life and sway.

## Kuluu side

- `kuluu-render/src/zone_particles.rs` spawns every auto-run generator outside `weat`. It removes exact duplicates of (name, mesh, position).
  So Kuluu runs one copy of each wata generator. The reference constructs both copies.
- Record density as `undecided` until a paired capture shows whether the doubled population is visible.

## Dangruf Wadi geysers (gap 646, `dwfc.5.6`)

The wata mechanism does not apply to the Dangruf Wadi geysers. The geysers are event-driven or scheduler-driven.

- Steam bursts (`effe/e_ev`, directory 0x8b85e0): generators kkj/kks/kbu/kkb 1..3 (kind 0x0E, mesh `kem1`, `hun1` for kkb), sounds sek1..sek3, and schedulers
  kkj2 0x8ba060, kkj1 0x8ba130, kkj3 0x8ba200. Generator positions: kkj2 (-133.49, 2.736, 133.12), kkj1 (-213.29, 2.736, 93.32), kkj3 (-66.89, 2.736, 533.419).
- The trial server starts them. Its `Zone.lua` registers three trigger cuboids at those sites.
  On entry it sends `startEvent(10/11/12)` and an entity visual 0x038 with `kkj2`/`kkj1`/`kkj3` to the `GEYSER_OFFSET` NPCs.
- Eruption with the 0x2C `wave` generator: directories ekn1/ekn2/ekn3 (0x8bd270, 0x8c0f70, 0x8c4d80).
  The `wave` generators have flags 0 (not auto-run). Schedulers kan1 0x8bd3b0, kan2 0x8c11c0 and kan3 0x8c4fd0 start them at stage +0x140.
  Other ekn generators are auto-run (ham2 0x1000, awaw 0x1001).
- Nothing in `ROM/0/52.DAT` or the event DAT `ROM/21/0.DAT` names kan1..kan3, kkj1..kkj3 or `wave` as bytes.
  The kan* trigger is not identified. Confidence: low.
- The current B16 poses sit near the `wave` setup positions. They show the auto-run ham2/awaw only, unless something starts kan*.
- Staging for the steam bursts: walk into a trigger cuboid with GM protection. Step out and in again to repeat.
  `!pos -133.1 3 133.2 191` (event 10, kkj2), `!pos -213.1 3 93.3 191` (event 11, kkj1), `!pos -66.8 3 533.4 191` (event 12, kkj3).
- Next check for kan*: idle at a `wave` pose for two Vana'diel hours (about 5 min) and record any eruption with the clock.

## Reason classes

- 619: `undecided` until a paired capture at the staged poses. If both clients show the mist, it can match.
  If Kuluu shows half the density, classify that difference separately.
- 646: unchanged here. The missing 0x2C parser on the Kuluu side stays `needs-fix` under `dwfc.5.6`.
