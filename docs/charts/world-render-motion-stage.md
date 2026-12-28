# Routine Motion stage charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000) and its DAT files.

## Motion stage duration

Scenario: `Event, death and swing Motion stages with a duration: clip playback rate in Kuluu against the stage length`.

### Question

When a routine Motion stage carries a duration, does the client fit the clip to it, cut it, or play it at its natural rate?
Does the kind of routine change that?

### Rule

- The client fits the clip to the duration. One pass of the clip takes the stage duration, so the clip is stretched or compressed.
- The clip length is `L = frames - 1`, from the motion resource. Its natural time is `2 * L / speed` units of 1/60 s.
- The stage duration is `D = duration * routine time scale`, in the same units.
- The playback rate is `natural time / D`. The frame advances by `frame time * 0.5 * speed * rate` on each update.
- With `D` at 0.01 or less, the rate is 1.0, which is the natural rate.
- The duration is for one pass. The stage pass count repeats passes, and 0 repeats until another motion replaces the clip.
- After the last pass, a clip on a body layer holds its last frame.
- A stage flag can limit playback to the first or second half. The rate still uses the full length, so it takes about half of `D`.
- One stage handler serves every routine. It has no event, death or swing case for the rate.
- The routine time scale is 1.0 by default. A requested routine length makes it `requested / authored`.
- A routine started with an action context can get 0.7: the context kind is not 14 or 15, and its count is more than 1.
- Child routines can inherit the scale.
- Death routines in the DAT files use this stage: `dead` in `ROM9/0/58.DAT` plays `ded?` for 296 units, one pass.
  Its clip has 75 frames at speed 0.5, so its natural time is 296 units and the rate is 1.0.
  Melee routines there (`ati0`, 104 units, 27 frames at 0.5) also give 1.0.
- Many stages are not at rate 1.0. `dead` in `ROM9/0/64.DAT` plays `ded?` for 163 units against a natural 197.8, so the rate is 1.21.
  About one stage in five with its clip in the same file differs from natural time by 2% or more.

### Inputs

- Stage: type `0x05`, duration `u16` at `+6`, clip id at `+8`, pass count in the low 7 bits of `+0x1E`, half flag in the top 4 bits of `+0x1C`.
- Motion resource (chunk type `0x2B`): frame count `u16` at data `+4`, speed `f32` at data `+6`.
- Routine time scale, and the frame time.

### Where it was read

- Stage interpreter `f_10057fb0`, case `0x05` at `0x1005cb23`. Duration `f_1005e590`, clip time `f_1005e660`.
- Start: `f_100cd920`, `f_100cd540`, `f_1001a660`, `f_1001acb0`, `f_1001ad00`.
- Frame advance: motion node vtable `0x1032b1c0`, update `f_1001a8e0`, queue update `f_1001b1f0`.
- Frame count decrement at load: `0x10019763` in `f_10019730`.
- Time scale: routine object `+0x9C`, set in `f_100573e0`, `f_10056c70` and `f_10056bb0`.

### Unknowns

- What the action context count is, and which starters pass an action context or a requested length.
- Whether the death, swing and event starters run at time scale 1.0.
- Whether the end of a routine stops a clip before its pass ends.
- How a blend into the next motion changes what is seen.
- The clip that the client looks up when the routine file and the actor both lack the id.
- The measured rate on screen.

## Locomotion motion of a remote player

Static read, 2026-12-28, game 30261102_0. No client was run.

Question: how does the client choose idle, walk or run for another player?

### Rule

- Each frame: new = frame displacement / (speedBase x dt / 60). The speed factor s = 0.75 x previous s + 0.25 x new.
- speed is the packet Speed byte x 0.1. speedBase is the packet SpeedBase byte x 0.1.
- new is 0 when the displacement is at most 0.0001 or speed is not above 0.
- A monstrosity actor clamps s to 1.0. Other actors clamp s to 3.0.
- s at most 0.0001 gives idle. Otherwise walk plays at rate 3s while 3s is at most 1.5. Above that, run plays at rate s.
- A clip that the model lacks leaves the current motion playing.
- The own character uses its intended movement x speed / speedBase, not its displacement.

### Where it was read

Speed `f_100c8930`, choice `f_100c8bb0`, play `f_100c83c0`, caller `f_100c63d0`, speed hand-off `f_1008e3f0`, monstrosity test `f_10084bc0` (entity +0x210).

### Unknown

A remote monipulator was observed in `idl0` while it walked. This rule predicts walk.
Read actor +0x824, +0x98, +0x94 and +0x7d8 during one such walk to decide.

### Play gates after the choice

`f_100c83c0` writes the current name (+0x7d8) only after a play succeeds. Two gates and the play can stop it.

- `f_100845f0` passes the object at actor +0x70 to `f_1008f250`. It stops the play when +0x120 has bit 0x200 and either +0x170 is 0x22 or `f_10087dc0` returns 3. The gate is skipped when `f_10085490` finds the actor among that object's own actors.
- `f_10087dc0` returns bits 20 to 21 of +0x12c when its bit 19 is set, else bits 13 to 14 of +0x124.
- `f_100d12d0` stops the play when actor +0x8a4 is set, or when a motion resource of the actor is absent or not loaded.

Which one holds for the monipulator is not known. Read +0x120, +0x124, +0x128, +0x12c and +0x170 of that object during one walk.
