# Character Models Displayed: static research (2026-12-04)

Bead: `kuluu-next-agai`. Actor: survey-0a90-w7. Static research only; no client ran.

## Evidence identity

- Recomp: `reference/xi-on-anything` pin `4cb22de1`, generated tree `generated/all`.
- Live game image `30261102_0`: code addresses equal the generated tree. Data addresses in this block are 0x11B0 higher.
  Examples: counter 0x1048a350 is live 0x1048b500; player handle 0x1047d600 is live 0x1047e7b0.
  Source: `docs/config-targeting-paired-observations-20261202.json` and `docs/animation-frame-rate-research-20261202.md`.
- Addresses below are generated-tree addresses. Keep them inside reference adapters.
- Statements are behavior descriptions. They are not executable observations until a paired trial confirms them.

## The frame pass and its order

- One function (0x10082d70, `funcs_009.c`) runs once per frame. It sets the model counter to 0. It sets the limit to config 0x3C, the slider value 25..50.
- It walks one list of scene objects from its head. New objects enter at the head (0x10081ae0).
- During the walk it does one bubble-sort step per pair on the float sort key at object +0x8C, in ascending order.
  When the next object has a smaller key, the pass draws that next object first and swaps the two.
  So a far object moves back to its place in one frame. A near object moves forward one place per frame. A still scene reaches full ascending order.
- The pass does not draw an object with a non-zero hide word (+0xB2) or a key below 0.
- The actor update (0x100c63d0) sets the key from the actor's 8 bounding-box corners in camera space. The key is the negated smallest z, with 1.0 as the start value.
  Inferred meaning: the camera depth of the farthest box corner. A negative key means the actor is behind the camera. The sign convention is inferred, not observed.

## Which actors count

The actor draw function 0x100cbde0 (`funcs_013.c`) changes the counter only at its tail (0x100ccd29-0x100ccdfa).
An actor reaches the tail only when all of these hold:

- It has a body model.
- Its fade alpha is at least 0.0001.
- It passes the frustum visibility test, or it skips that test.
  The test runs again every 4 frames on a per-actor phase. Between runs the cached result applies. Off-screen actors take a cheap path and do not count.
  These actors skip the test: the local player, event actors (flag A below), entity +0x12C bit 17, entity +0x130 bit 0, actor +0x9F8, and a global override.

## The tail rule

1. Exempt: draw, then add 1 to the counter.
   - The local player. Vfunc +0x304 (0x100a4640) is true only for the actor of the player handle. The handle getter (0x10081550) finds the entity with entity +0x120 bit 9.
     All three actor vtables that reach this draw use the same +0x304 function.
   - Flag A: entity +0x120 bit 7 or bit 8. Event start (0x100bd1a0) sets bit 7 on the event's actors. Event end clears bits 7 and 8. The bit 8 setter was not found.
2. Others: add 1 to the counter. Draw when the counter is below the limit.
   So, by position in list order among all actors that reached the tail, position k draws when k is at most limit - 1. Exempt actors use positions too.
3. Over the limit, the actor still draws when one of these holds:
   - Flag B: entity +0x12C bit 27, and either entity +0x128 bit 3, or (actor +0x88 bit 3 clear and entity +0x128 bit 4).
     The 0x00D handler (0x10099ae0) copies +0x12C bit 27 from packet byte 0x28 bit 5, and +0x128 bit 4 from byte 0x22 bit 3. Offsets count from the packet start.
     The +0x128 bit 3 setter was not found. Meaning: unknown.
   - A linked actor in slot 0 or 1 (+0x768, +0x76C) has model flags equal to 4. See "Linked-actor exemption".
   - Actor +0x728 is 0 or 1.
4. Otherwise the body draw (0x1002b6e0) is skipped for this frame. The counter still holds this actor.

## Actor +0x728

- The model holder sub-object sits at actor +0x674. Actor +0x728 is its field +0xB4. Actor +0x6A4 is its flags field +0x30.
- The holder constructor (0x1002b4b0) sets +0xB4 to 0.
- The body draw (0x1002b6e0) sets a global primitive total to 0 at entry. The mesh draw (0x1002dc10) adds the primitive count of each indexed draw call.
  The body draw stores the total in +0xB4 at each exit.
- When the body parts are not ready (0x1002c2d0 false), the body draw exits early and stores 0.
- Meaning: primitives submitted by the actor's last body draw.
- Consequences:
  - A culled actor does not run the body draw. It keeps its last value (2 or more) and stays culled while over the limit.
  - A new actor has 0. It draws once, then is culled on later frames when its position is over the limit.
  - An actor whose model is still loading is never culled.

## Linked-actor exemption

- The constructor 0x100d7240 links an attached actor and the entity's main actor in both directions. The slot comes from the actor class at +0xA4.
  Classes 0x25-0x34 use slot 1. Classes 0x35-0x3C use slots 2-9. Classes 0x52 and 0x53 use slots 10 and 11. Other classes use slot 0.
- Model flags (+0x6A4) writers found: the actor update keeps only bit 0x10 each frame. The body draw sets bit 0x01 at entry. A ready body sets 0x12. A later pass in the same body draw sets 0x04.
- With these writers the value is never exactly 4. So this exemption is unreachable in the static trace. Confidence is medium; a block copy could still write the field.

## Not governed by this rule

- The shadow setup earlier in 0x100cbde0 runs before the tail. It is not known whether a culled actor keeps a ground shadow.
- Name plates have another owner. It is not known whether a culled actor keeps its name plate.

## Agreement with earlier trials

- survey-4ce9-w49 (`docs/config-clipping-distance-paired-observations-20261203-w49.json`): counter 29, limit 25, no visible omission.
  The rule predicts that the 5 farthest counted actors are hidden. There is no occlusion test, so occluded shop-interior NPCs count and can be the hidden ones. This agrees, but it does not prove the rule.
- zz74 (2026-12-02): 23-24 counted actors in Lower Jeuno, so limit 25 hides nothing.

## Trial that confirms the rule

- Use the crowd fixture (bundle `kuluu-next-4y3c`, member C1: one `!exec` loop delivers 48 0x00D spawns).
- Place at least 32 bodies on open ground in front of a fixed camera, in rows about 2 yalms apart in depth.
- Read the live counter (0x1048b500) to confirm at least 30 counted actors.
- At limits 25, 30, 37 and 50, capture both clients and list the visible bodies by name.
- Expected on the reference: the farthest (counter - limit + 1) non-exempt bodies are hidden.
- Optional reference probe: for each hidden body, read actor +0x728 through the entity table and entity +0xA0. Expect 2 or more.
- Also record whether hidden bodies keep a name plate and a shadow.
