# Footstep sound choice and step timing chart

Read from game 30261102_0 (`build/reference-november/generated`, install `build/game-installs/30261102_0`).
[The volume chart](audio-own-footstep-volume.md) covers loudness.

## Footsteps by model movement type and Orc step cadence

Scenario: `Footsteps of a Large movement-type model, and Orc step cadence`.

### Question

How does the client choose a footstep sound, for a model of the Large movement type and for an Orc?
What sets when a step sounds? Is there more than one sound, and do ground material or movement type change the sound id?

### Rule

Timing

- A step comes from the posed skeleton, not from a timer and not from a motion event.
- Each actor update tests two skeleton reference points, 9 and 8. Movement type 2 also tests points 11 and 10.
- A step occurs when a point moves from above the actor's origin height to at or below it, between two updates.
  The height is relative to the actor, not to the ground under the foot (Y is taken as positive downward).
- The cadence is therefore the crossings of the playing clip at its playback rate. No Orc-specific rule exists.
- Several points that cross in one update give one sound.
- A step is allowed only while the current motion is not the idle motion (`idl?`).
  Movement type 3 ignores this test. A routine command and two actor flags can also lift it.
- No step occurs when the eye is 30 yalms or more from the actor, or when the ground material is 0.

Sound name

- The sound is a resource (type `0x3D`) named by four characters: `0`, ground material, footstep group, variant.
- The ground material is that of the collision triangle under the actor. Values above 9 are not remapped here.
- The footstep group and variant come from the model's `info` chunk (type `0x45`), data bytes 1 and 2.
  A group of 1 to 9 is that digit. A group of 10 or more is a letter: 10 is `a`, 35 is `z`.
  The variant character is `1` plus byte 2. A group of 0 or less gives no sound.
- The movement type is byte 0 of the same chunk. It is not part of the name.
- The first chunk that gives a value of 0 or more sets each byte. For a player character, the feet equipment
  model's `info` chunk overwrites group and variant.
- The directory is `fses` in the zone DAT. In weather `rain`, `squl` or `bolt` it is `fser`,
  unless actor byte `+0x17C` is set.
- One name is one resource with one sound id. There is no random choice and no alternation.

Missing names

- Under a flag of the zone object (`+0x1CF`), material 3 falls back to material 2.
- Otherwise the client looks for the same directory in the model's own resource.
- The last fallback is the resource `foot` (sound id 12, `ROM/0/0.DAT`, directory `syst/soun`).

Orc

- Orc models 612, 614, 615, 616, 620, 624, 628, 629 and 2042 have movement type 0, group 9, variant byte 0.
  The name is `0<material>91`.
- Model 614 holds no `fses` or `fser` directory, so the zone directory supplies the sound.

| Material | 1 | 2 | 3 | 5 | 6 | 7 | 8 | 9 | a |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `fses` sound id | 115001 | 115006 | 115008 | 115005 | 115003 | 115002 | 115004 | 115007 | 115010 |
| `fser` sound id | 115011 | 115015 | 115016 | 115014 | 115013 | 115012 | 115004 | 115007 | 115018 |

- The ids are from zone 103. Zone 100 gives the same id for each name that it holds, and holds no material 3.
- Neither zone holds material 4, so it reaches the fallbacks.

Movement type values in NPC model DATs

| Value | Effect on footsteps | Sample models |
| --- | --- | --- |
| 0 | Points 9 and 8 | 614 (Orc), 298 |
| 1 | Same as 0 in the footstep handler | 348, 384, 2027 |
| 2 | Adds points 11 and 10 | 340, 388, 401, 2162 |
| 3 | No idle test; no footmarks and no ground effect | 278, 516 |

### Inputs

- Posed reference points of the model, this update and the previous one.
- Ground material of the collision result, current motion name, weather, zone DAT.
- Model `info` chunk bytes 0 to 2; equipped feet model for a player character.

### Where it was read

- Handler `0x100D4BC0`, called at `0x100C7671` in the actor update `0x100C63D0`.
  Height threshold 0.0 at `0x1032A5D8`. Reference point position: `0x100D4800` (vtable slot `0x1C8`).
- Ground material: actor `+0x174` (vtable `0x218`), set in `0x100A4ED0` from the collision result of `0x1016A510`.
  The collision routines (such as `0x1016A980`) assemble it from the high bits of the triangle indices.
- `info` load: `0x100CF210`, offsets `+0x30` to `+0x32` into actor `+0x878` to `+0x87A`.
  Equipment override: `0x100D0B50`, slot 5.
- Motion names: `0x100C5D60` sets the idle name at `+0x7C8`; `0x100C83C0` sets the current motion `+0x7D8`.
- Forced-step counter `+0x8AB`: `0x100D53F0`, `0x100D5400`, called from the routine command handlers.
- DAT: model id below 1500 is file id 1300 plus the id. Orc model 614 is `ROM/6/96.DAT`.
  Zone 100 is `ROM/0/120.DAT`; zone 103 is `ROM/0/102.DAT`.

### Unknowns

- "Large" is not a name that was found in the client. Kuluu gives that name to movement type 2.
- Why a moving actor behind the camera makes no step, as a w62 reference trial heard
  (`docs/other-actor-footstep-rule-reference-observations-implement-0e8f-w62-20261224.json`).
  The handler has no view test; a pose or update cull was not followed.
- The frames of the Orc walk and run clips at which the points cross, and so the steps per second.
- Which skeleton bones the reference points 8 to 11 are.
- Which actor kinds reach the handler. The update calls it for kinds 0, 1, 4, `0x1C`, `0x1F` and two predicates.
- The meaning of actor byte `+0x17C`, zone flag `+0x1CF`, actor word `+0xB2` (suppresses steps) and the early exits.
- What movement type 1 changes outside the footstep handler.
- Whether a second system plays a step sound for some models. Orc model sound resources were listed by name only.
- What the other fields of a sound resource do (for example a pitch or priority field).
