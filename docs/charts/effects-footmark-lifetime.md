# Footmark count and age chart

Read with `scripts/reference_function.py` from game build 2026-11-02, install `build/game-installs/30261102_0`.
[The footstep sound chart](audio-large-model-footsteps.md) covers the shared step test.

## Footmarks behind a running character

Scenario: `Footstep Effects: live footmark particle element count and element ages behind a running character while both
clients run at once`.

### Question

With Footstep Effects on, what makes a footmark: a foot crossing, a timer, or a distance?
How many particles does one step make, how long does one live, and what advances its age?
Can a slow or uneven frame rate add footmarks or keep old ones longer?

### Rule

When a footmark is made

- The footstep handler makes footmarks. No timer and no travelled distance takes part.
- A step is a skeleton reference point going from above the actor's origin height to at or below it, between two updates.
  Points 9 and 8 are tested. Movement type 2 adds points 11 and 10.
- One update makes at most one footmark, however many points cross in it.
- All of these must also hold:
  - the Footstep Effects global is not zero;
  - the ground material is 3, 4 or 8;
  - the movement type is not 3;
  - the step passed the sound tests of the footstep chart: moving (or a lift of that test), eye under 30 yalms,
    footstep group above 0, and a loaded step directory.
- A missing step sound does not stop the footmark.

How many

- One qualifying step creates one particle element, from one call of the generator named `fmrk`.
- The handler uses the `fmrk` generator of the actor's own resource. Without one, it uses the system one.
- The system generator creates a plain element from the model `fmk1`.
- The handler sets the generator's scale on all three axes from the actor, before the call.
- So the live count is the number of qualifying steps in the last lifetime.

How long

- The system `fmrk` element lives 180 sixtieths of a second, with a random addition of 0. That is 3 seconds.
- Each element update subtracts the client's frame time, in sixtieths, from the remaining life.
- The element is removed in the update where the remaining life falls below 1.
  At 30 frames each second this is the 90th update.

Frame rate

- The frame time is the truncated mean of the last four frame times, clamped from the frame divisor to 20.
  It is not the current frame's own time. [The movement step chart](movement-step-and-wall-correction.md) gives the source.
- Below 3 frames each second the clamp makes an element live longer than 3 seconds of real time.
- With uneven frames the truncation drops fractions. Ages then advance slower than real time, so an element can stay longer.
- A slow or uneven frame rate cannot make two footmarks from one update.
  Two crossings in one update merge into one. A foot that goes down and up between two updates is missed.

Not a footmark

- The same step also runs a second generator on any non-zero material. Its name is `0` or `w`, the material digit, then `00`.
  It is the ground effect, and it is not part of the footmark count.

### Inputs

Posed reference points this update and last, ground material, Footstep Effects setting, movement type, footstep group,
eye distance, actor scale, and frame time.

### Where it was read

- Footstep handler `0x100D4BC0`. Footmark block from `0x100D51AB`: global `0x10457C20`, materials 3, 4 and 8,
  generator kept at actor `+0x818`, scale at object `+0x84` to `+0x8C`, one call of `0x1004E8D0` with argument 0.
- Setting: `0x10002E20` stores the global. Its one caller is `0x101ABC20`, config id 63, which passes `1 - value`.
- Creation: opcode 1 of `0x1004E8D0`. Life is the signed word at `+0x22` of that opcode, and `+0x24` is the random span.
  It is stored at element `+0x110` and `+0x114`. Kind byte `0x0E` selects the element built by `0x10044890`.
- Element update: vtable `0x1032C018` slot `0x20` (`0x10045A40`), then `0x10044AE0`. The limit 1.0 is at `0x1032A61C`.
- Age step: `0x10069F90`, called from `0x1006B270`, stores `0x10014CF0` in `+0xEB0` of the object at `0x1047D158`.
- Frame time: loop `0x10011A00`, ring of four at `0x10457B14`, factor 0.25 at `0x1032ACE4`, cap 20 at `0x1032ACE0`.
- DAT: `ROM/0/0.DAT`, `syst/effe/fbib`, chunk `fmrk` of type 5 at `0x50E70`. Life 180 is at chunk offset `0xC2`,
  the random span 0 at `0xC4`. A keyframe chunk `fmrk` of type `0x19` follows at `0x50FC0`.

### Unknowns

- That config id 63 is the Footstep Effects menu row, and which menu value is on.
- That the element list walk calls each element's update exactly once per client update, also when it is out of view.
- The fade, colour, size and rotation of a footmark over its life. The other `fmrk` opcodes and the keyframe were not read.
- Whether the actor scale reaches the element's drawn size.
- Whether an element pool limit can refuse or remove a footmark.
- Steps per second of the run clip for each race, and so the live count of a running character.
- Which frame time advances the run clip, and so the steps in one second of real time under load.
- Actor word `+0xB2` and flags `0x300000` at `+0x840`, which can suppress one step.

## Footmarks of NPCs and monsters

Scenario: `Footstep Effects: footmarks and ground dust of walking NPCs and monsters`.

### Question

Does the footstep handler run for actors that are not players?

### Rule

- The handler tests no actor kind. A player, an NPC, a monster and a pet leave footmarks by the same rule.
- The actor status admits the call: 0, 1, 4, 0x1C, 0x1F, 5 and 0x55. The last two belong to riders.
- So a standing or walking NPC, a fighting monster and an event actor all qualify.
- The model decides the rest. It needs a footstep group above 0 and a movement type other than 3.
- The ground effect of the step (`0` or `w`, the material digit, `00`) has no actor test either. It needs only a loaded model.
- Four model files hold their own `fmrk`: files 39275, 39276, 55295 and 55296. Two of them have the root name `ride`.
  Their life is also 180 with a random span of 0. No NPC or monster file outside these holds one.

### Evidence

- A trial in shallow water saw 31 live footmarks with one runner and roaming monsters, and 14 with two runners
  (`docs/mount-footmark-spirit-paired-survey-b64a-w106-20261227.json`). One runner alone keeps at most 9.

### Kuluu

- Kuluu took the landing of a player only, and gave other actors the step sound alone.
- Now each landing that passes the handler tests leaves its marks and ground effect. The change is uncompiled.

### Where it was read

- Call `0x100C7671` in the actor frame `0x100C63D0`, after the status tests from `0x100C7638` (5 at `0x10095680`, 0x55 at `0x100956A0`).
- Handler `0x100D4BC0`: footmark block `0x100D51AB`, ground effect call `0x100D5368` to `0x100D63F0`, model test `0x100D12D0`.

### Unknowns

- Actor byte `+0x8AC` bit 0 ends the handler at its start. Its two writers have no direct call, so its cause is not known.
- What the own `fmrk` of the four files looks like. Kuluu uses the system one for them.
- No paired frame shows a monster's footmark in Kuluu.
