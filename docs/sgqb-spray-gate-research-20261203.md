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
  The kan* trigger is a server 0x038 `kanN`; see [kan scheduler trigger](#kan-scheduler-trigger).
- The current B16 poses sit near the `wave` setup positions. They show the auto-run ham2/awaw only, unless something starts kan*.
- Staging for the steam bursts: walk into a trigger cuboid with GM protection. Step out and in again to repeat.
  `!pos -133.1 3 133.2 191` (event 10, kkj2), `!pos -213.1 3 93.3 191` (event 11, kkj1), `!pos -66.8 3 533.4 191` (event 12, kkj3).
- The kan* staging is in [kan scheduler trigger](#kan-scheduler-trigger). It replaces the earlier idle check.

## Reason classes

- 619: `undecided` until a paired capture at the staged poses. If both clients show the mist, it can match.
  If Kuluu shows half the density, classify that difference separately.
- 646: unchanged here. The missing 0x2C parser on the Kuluu side stays `needs-fix` under `dwfc.5.6`.

## kan scheduler trigger

Survey worker: survey-4ce9-w29, 2026-12-03. Static research only. No client was launched. No lease or lock was taken.
Identity is as above: game 30261102_0, `ROM/0/52.DAT` (file 291), event DAT `ROM/21/0.DAT` (file 6011), reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
Recomp citations are instruction addresses in `reference/xi-on-anything/generated/all/funcs_*.c`.

### Result

kan1..kan3 are server-triggered. The trigger is an s2c 0x038 entity animation with FourCC `kan1`, `kan2` or `kan3`.
The caster is the invisible `blank` NPC at the matching eruption site.
The client has no clock, weather, zone-in or event-script path that names kan*.
The trial server (LSB) never sends kan*, so the eruption needs a GM `!exec` or a synthetic 0x038 in the trial.

Confidence:
- High that no client-side path starts kan*. The DAT bytes, the scheduler shape and the recomp lookup paths agree.
- Medium-high that retail sends 0x038 `kanN` to NPCs 17559913..17559915. This is inferred from the matching kkj route and the NPC positions. No retail capture shows it.
- Medium that the reference resolves `kanN` for those NPCs. The scope reach from a model-50 NPC to the zone DAT was not traced. The kkj route depends on the same reach. The B16 trial confirms it.
- Retail eruption cadence: unknown. It is server-side.

### Evidence 1: the DAT data

- `kan1` 0x8bd3b0, `kan2` 0x8c11c0 and `kan3` 0x8c4fd0 are the only bytes `kan1`..`kan3` in `ROM/0/52.DAT`. `ROM/21/0.DAT` has no `kan`, reversed `nak1`, `ekn1`, `kkj1` or `wave` bytes.
  (The other `kan` hits are the `skan` generators.)
- kan1..kan3 have the same shape as the server-triggered kkj1..kkj3 (0x8ba130, 0x8ba060, 0x8ba200).
  Both start with op 0x01, then start generators with op 0x02, then end with op 0x1E. Neither has an auto-start op (`zone-scheduler-stages`, `auto_start=false`).
- kan1 timeline (60 Hz routine clock): `skan` (sound 2038) at frame 0, steam and splash generators from frame 0.
  `wave` (0x2C) starts at frame 920 (about 15.3 s) for 500 frames (about 8.3 s). Op 0x1E on `skan` at frame 2200. The routine ends at frame 2800 (about 47 s).
- Generator positions (`zone-generators 191`): ekn1 `ham2` (-425.4, 5.29, 18.32); ekn2 `ham2` (-225.4, 5.29, 538.32); ekn3 `ham2` (-466.0, 5.29, 218.42).
  The `wave` generators are at (-432.21, 5.35, 6.09), (-232.21, 5.35, 526.09) and (-472.81, 5.35, 206.19).

### Evidence 2: the NPCs (client name list and LSB placement)

- Client NPC name list for zone 191 (file id 6911, `ROM/27/0.DAT`): entities 0x10bf15c..0x10bf15e and 0x10bf169..0x10bf16b have empty names.
- LSB `vendor/server/data/zones/Dangruf_Wadi/npcs.yaml` places `blank` NPCs (look standard model 50, entity_flags 2051) at:

| NPC id | Index | Position | DAT site | FourCC |
| --- | --- | --- | --- | --- |
| 17559900 | 0x15c | (-133.394, 2.937, 133.122) | e_ev kkj2 (-133.49, 2.736, 133.12) | `kkj2` (LSB sends it) |
| 17559901 | 0x15d | (-213.203, 2.937, 93.392) | e_ev kkj1 (-213.29, 2.736, 93.32) | `kkj1` (LSB sends it) |
| 17559902 | 0x15e | (-66.750, 2.937, 533.382) | e_ev kkj3 (-66.89, 2.736, 533.419) | `kkj3` (LSB sends it) |
| 17559913 | 0x169 | (-426.233, 9.974, 17.601) | ekn1 awaw (-426.462, 9.821, 18.699) | `kan1` (not sent) |
| 17559914 | 0x16a | (-226.173, 9.983, 537.698) | ekn2 awaw (-226.462, 9.821, 538.699) | `kan2` (not sent) |
| 17559915 | 0x16b | (-466.657, 9.954, 218.020) | ekn3 awaw (-467.062, 9.821, 218.799) | `kan3` (not sent) |

- LSB `Zone.lua` sends `kkj*` to the first three NPCs from trigger cuboids. No LSB script or source string names `kan1`..`kan3` (search of `/server/scripts` in `xi-trial-map-1`).
  So retail most likely has a server timer or trigger for the second three NPCs that LSB omits. LSB is a route, not an authority.

### Evidence 3: recomp lookup paths

- s2c handler registration: f_10094190 at 0x10094513 pushes id 0x38 and handler 0x1009dee0, then calls 0x100fc4f0. f_100fc490 stores it in the handler table at +0x44364.
  The receive loop f_100fa710 calls that table at 0x100fa957..0x100fa975.
- 0x038 handler f_1009dee0 (funcs_010.c):
  - It reads the caster index at packet +0x10 and the target index at +0x12. Both must be live in the entity table 0x10481ca0.
  - Their ids must equal packet +0x04 and +0x08. Both actors need word +0x120 bit 9 set.
  - FourCC `hov1` has an extra settings check (option 0x92). Other FourCCs go to caster vtable +0x298 with (FourCC, target actor, 0) at 0x1009e079.
- Vtable +0x298:
  - f_10084c30 searches the actor resource root (vtable +0x1dc, actor +0xb4) subtree for kind 7 with that name (0x10072430). It starts the routine through 0x10056c70.
  - f_100cee40 (other actor vtables) first does the widening actor-scope search f_100ce480. Then it searches the global root `[0x1047e2d8]+0x40008` (DAT 0 `syst`). It starts the routine through 0x10056c70.
- Other named scheduler lookups (kind 7 through 0x100724c0) are fixed names: door `open`/`clos` (f_100acba0, f_100ad060, f_100ad130).
  The weather path f_10168c20 looks up `weat` directories and kind 0x19 keys, not schedulers. None of them takes a name from the clock or from a zone table.

### Ruled out

| Candidate | Evidence against |
| --- | --- |
| Zone scheduler table keyed by Vana'diel time | No chunk in 52.DAT names kan*. kan1..3 have no auto-start op. The weather path reads only `weat` keys |
| Weather or time sub-scheduler | No `weat` ancestor. No weather chunk names kan*. No clock read in the 0x038 or lookup paths |
| Event script (event DAT 6011) | No kan, ekn or wave bytes in `ROM/21/0.DAT` |
| s2c 0x00A zone-in, 0x05F, other zone packets | None carries a scheduler FourCC. Only the 0x038 handler passes a packet FourCC to a scheduler lookup |
| NPC model that references kan* | Model 50 `blank` NPCs. The name kan* occurs only in the zone DAT |
| kkj steam bursts chaining into kan* | kkj1..kkj3 start only sek/kks/kkj/kkb/kbu generators |

### Staging for B16

- Vana'diel time and weather: any. Do not run `!addtime`.
- Trigger by GM command (preferred, no fixture). Both characters must be in zone 191 within about 50 yalms of the NPC, so the NPC is spawned on both clients:
  - `!exec GetNPCByID(17559913):entityAnimationPacket('kan1')` at the ekn1 pose `!pos -426.21 4.1 -4.3 191 171`.
  - `!exec GetNPCByID(17559914):entityAnimationPacket('kan2')` at the ekn2 pose `!pos -236.07 4.0 527.13 191 11`.
  - `!exec GetNPCByID(17559915):entityAnimationPacket('kan3')` at the ekn3 pose `!pos -472.81 4.43 192.19 191 192`.
  - The NPC is about 22..27 yalms from each pose.
- Timing: call the trigger time t0 (one command reaches both clients). Capture 30 fps from t0 to t0 + 48 s.
  The `wave` sheet is expected from about t0 + 15 s to t0 + 24 s. The steam column runs from t0. The `skan` sound plays from t0 to about t0 + 37 s.
  Record s2c 0x038 receipt time on both clients. Wait 50 s before the next trigger.
- Camera: point the camera at the `wave` position, with the NPC column in frame.
- Fallback synthetic s2c 0x038 (no fixture exists; do not assume one). 0x14 bytes, little-endian:

| Offset | Field | Value for kan1 |
| --- | --- | --- |
| 0x00 | u16 id and size | 0x0A38 (id 0x038, 5 words) |
| 0x02 | u16 sequence | provider |
| 0x04 | u32 caster id | 0x010BF169 (17559913) |
| 0x08 | u32 target id | 0x010BF169 |
| 0x0C | char[4] FourCC | `kan1` (6B 61 6E 31) |
| 0x10 | u16 caster index | 0x0169 |
| 0x12 | u16 target index | 0x0169 |

  For kan2 use id 0x010BF16A, index 0x016A and `kan2`. For kan3 use id 0x010BF16B, index 0x016B and `kan3`.
  Bytes for kan1: `38 0A ss ss 69 F1 0B 01 69 F1 0B 01 6B 61 6E 31 69 01 69 01`.
- Kuluu: s2c 0x038 has no decoder or handler, and there is no 0x2C parser (`dwfc.5.6`). Expect no eruption in Kuluu.
  Score 646 `needs-fix` if the reference draws the sheet. If the reference draws nothing after a received 0x038, record the scope-reach question as unresolved. Do not record it as matched.
- The earlier "idle two Vana'diel hours" check is withdrawn. The trial server never sends kan*, so idling shows only the auto-run ham2/awaw.
