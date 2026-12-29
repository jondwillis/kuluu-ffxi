# World render: engaged monster motion

Static chart, 2026-12-29. Baseline game build `30261102_0`. No client was run.
It builds on [motion stage](world-render-motion-stage.md) and [bee clips](world-render-bee-clips.md).
Times are in ticks of 1/60 s. The example model is standard model 272, the bee (`ROM/172/70.DAT`).

## Monster attack motion after its target dies

Question: a monster is engaged and its target dies. Which motion plays, on which layers, and when does it change?

### Rule

- The monster's own status selects the idle. Nothing about the target is an input.
- Status 1 (engaged) asks for the battle idle `btl?`. Status 0 asks for the normal idle `idl?`. Status 2 and 3 ask for `cor?`.
  A moving actor asks for its walk or run clip in place of either idle. The speed test comes after the status test.
- So after the target dies, the monster stays in `btl?` until the server changes the monster's own status to 0.
- The request plays every clip with those three letters. For the bee that is `btl0` on layer 0 (body) and `btl1` on layer 1 (wings).
  The normal idle is `idl0` and `idl1`, on the same two layers.
- The client asks again in two cases: the wanted name or rate differs from the last one played, or a clip ended its last pass.
  The second case counts only the newest clip of layer 0, 1 or 2. A new clip on layer 0 cancels it.
- An attack routine can also ask. `ati2` does it in its last stage, at tick 68, with a blend of 20 ticks.
- Each request starts every layer of the set again at frame 0, also when the same clip already plays. The blend is 16 ticks when no clip has ended.
- An attack clip of the bee (`at00`, `at10`, `at20`) uses layer 0 only and plays one pass. The wing clip goes on during the attack.
- An attack of another actor holds the monster's status in the same way while the monster is its target.
- When the attack clip ends, the client asks for the idle of the current status. While status is 1, **each attack ends with a new start of `btl0` and `btl1`**.
- A `btl1` start after the target's death is therefore the end of an attack, or a first engage. It is not a special reaction to the death.
  No rule starts `btl1` on a monster whose status is 0.

What an attack in progress does:

- An attack routine holds the attacker for a set time: 46 ticks in `ati0` (clip 60), 54 in `ati1` (clip 64) and 48 in `ati2` (clip 68).
- During the hold the client makes no idle request, and it does not apply a new status. It keeps the new status and applies it when the hold ends.
  A hold that is never released ends by itself after 1800 ticks.
- So the attack is not cut at the moment of the server's change. After the hold, a status that changed to 0 asks for `idl?` at once.
  That request blends over the last 14 ticks (`ati0`), 10 (`ati1`) or 20 (`ati2`) of the attack clip.
- With no status change, the clip plays to its end, and then `btl?` starts.
- A stage of the attack routine also holds the target, for 30 ticks in `ati0`, 38 in `ati1` and 32 in `ati2`. The target's own change to dead waits for that.
  The target thus falls about when the blow lands, not when the packet arrives.

Leaving status 1 also starts routine `bton`, and entering it starts `ntob`. The bee has `ntob`, which plays a sound and no motion. It has no `bton`.

Facing:

- The monster's heading comes from its own position updates. The status and the target do not turn it.
- The s2c 0x00E field at offset 0x2C is stored, but it feeds the name colour only.
- So the monster keeps its last heading toward the dead target until the server sends another heading.

### Prediction for the recorded trace

| Moment | Reference starts |
|---|---|
| Last attack before or across the death ends, status still 1 | `btl0`, `btl1` |
| Server sets the monster to status 0 | `idl0`, `idl1` |
| Status 0 arrives during an attack | `idl0`, `idl1` at the end of the hold, and no `btl1` |

Whether `btl1` appears after the death depends on the time between the end of the last attack and the status change.
Two clients that see the same packets can differ here if one applies the status earlier, or ends the attack later.

### Check against a stored trace

Read after the rule was written: `artifacts/implement-2d89/s60/fk50.13/fight_ref.json` and `after_ref.json` (22 and 26 samples per second).

- While the target lives, every attack end already starts `btl0` and `btl1` together. The start after the death is the same event, and `idl0` and `idl1` follow it.
- New clips come in on both layers at once, and the old `btl1` plays under the new one for about four updates.

### Inputs

- Entity status: s2c 0x00E byte 0x1F. The attack routine, from the action packet. Heading and position from s2c 0x00E.
- Stage durations in the model's attack routine, clip pass counts, and the clips the model holds.

### Where it was read

- Idle choice `f_100c8bb0`: status table `0x100c8e74` and `0x100c8e58`. Battle idle name at actor `+0x7d4`, normal idle at `+0x7c8`, set in `f_100c5d60`.
- Request `f_100c83c0`: hold test at `0x100c844b`, name test at `0x100c8471`, ended test at `0x100c845d` (flag `+0x79c`), blend at `0x100c8613`.
- The flag is set at the end of the last pass in `f_1001a8e0` (`0x1001aa0a`: newest clip, layer below 3) and cleared by a new layer 0 clip in `f_1001a660`. Start of a clip: `f_1001ad00`.
- Status change `f_1008e9a0`: wanted value `+0x16c`, applied value `+0x170`, gate `f_1008b460` on the hold count `+0x11c`. Release `f_100a4160`, limit `0x708`.
- Status effects `f_1008c6c0`: `ntob` at `0x1008c9af`, `bton` at `0x1008c820`.
- Attacker hold: stage type `0x59`, `f_10062650` and `f_10062600`. Target hold: stage type `0x20`, `f_100601f0`.
- s2c 0x00E `f_1009b550`: status at `0x1009c16d`, field 0x2C at `0x1009bd0d`, read in `f_1008db40`. Entity move `f_1008cd90`.
- Idle stage of a routine: type `0x28`, `0x1005b0c8` in `f_10057fb0`.
- DAT chunks `ati0` `0xbf0`, `ati1` `0xaf0`, `ati2` `0x9f0`, `ntob` `0x3e0`, `btl0` `0x18400`, `btl1` `0x2c730`.

### Unknowns

- When the server sends the monster's status 0 after the kill, and whether it sends a new heading or a move first.
- Whether an action packet that arrives after the death still starts an attack routine.
- The blend time when a clip has ended (`f_100d4b20`).
- Whether a common routine that the attack calls (`dada` calls `atpr`, `crtl` and `dam0`, which were not decoded) turns an actor.
- Whether a missing `bton` has any effect.

## Two monsters overlapping on one spot

Question: does any drawing, movement or motion code change a monster because another one overlaps it?

### Rule

- No such code was found. Each monster is moved and animated from its own entity data.
- Position: the entity goes to the position that its own s2c 0x00E gave, over its own number of ticks. No step tests the distance to another monster.
  The client does not separate monsters, and it does not choose a place to stand around the target. Two monsters that the server puts on one spot stay there.
- Motion: idle, hold, attack clip and status belong to each actor. An attack of one does not delay or restart the other.
- Their clips stay in phase only when both started on the same frame. Nothing aligns them or moves them apart.
- The only code found that ties one actor to another is an explicit attachment. A routine stage sets it, and its default is off. The bee's attack routines have no such stage.
- The only distance order found decides which models are loaded first and which are dropped at the limit. Two near monsters have about the same distance.

### Inputs

- For each monster, its own position, heading, status and action packets.

### Where it was read

- Entity update `f_1008e9a0` and entity move `f_1008cd90`. Actor update `f_100c63d0`.
- Search: from these, the terrain step `f_100d4bc0` and ten more of their callees, all direct calls to `0x100xxxxx` were followed to depth 3, 486 functions.
  Two of them loop over the entity table `0x10481ca0`: `f_10081550` and `f_10081600`. Both only find an actor by its id.
- Attachment `+0x7a4` of the actor: default at `0x100c62d6`, set in `f_10061fd0`, used at `0x100c6f4a`.
- Distance lists `0x104871d0`: filled at `0x1008ed3c`, used in `f_10095900` (model load and release).

### Unknowns

- Calls through function tables were not followed by the search. A test between actors that is reached only that way would be missed.
- Which of two overlapping bodies is drawn in front where they intersect, and the draw order of their transparent parts.
- Whether the server moves one of them apart.
