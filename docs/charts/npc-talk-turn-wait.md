# NPC talk start charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).
Event DAT `ROM/21/39.DAT` (zone 230).

## First line of a talk event behind an NPC

Scenario: `Talk from behind an NPC: the first event line waits until the actor's turn ends`.

### Question

At a talk event, what does the event wait for before its first line: the NPC's turn, the player's turn, a fixed time, or nothing?

### Rule

The wait is in the event script, not in the talk start. A script that wants it uses these three opcodes before its first message:

- `1E <player>` sets the script actor's target yaw to face the player. It does not wait.
- `6F` is a fixed wait of at most 16 frame-time units (1/60 s).
- `70` waits while the script actor still turns. The turn counts as done within 16 of 4096 yaw units (1.4 degrees) of the target.
  It then stops the turn-left and turn-right motions (`tl0 `, `tr0 `).
- The turn motion starts only when the yaw difference is more than 512 units (45 degrees).

So the first line waits for the fixed time and then for the NPC's turn. From behind, the turn is the longer part.
These opcodes do not wait for the player's turn: `1E` sets only the script actor's yaw, and `70` tests one actor.
A script without `70` does not wait for a turn.

Sample: Amaura (actor 17719327), events 645 and 646. Both start with `1E <player>`, `6F`, `70`.
Then each starts a motion of the NPC and prints the first message (`1D`).

### Inputs

- The event script's opcodes before its first message.
- The angle between the NPC's heading and the direction to the player.
- The NPC model's turn speed.

### Where it was read

- Opcode table `0x100bc960` through `f_100bc280`: `1E` is `f_100b2d20`, `6F` is `f_100b07f0`, `70` is `f_100b7dd0`.
- Actor update `f_1008cd90`: target yaw at event struct +0x154, turning bit 0x2 at actor +0x12c.
- Turn test `f_1008d910`; turn motion start `f_1008af60`; stop `f_1008af20`.
- Look-at state set by `1E`: `f_100b8810`.
- DAT: Amaura block of `ROM/21/39.DAT`, event 645 at code offset 365 and 646 at 470.

### Unknowns

- The turn speed, so the length of the wait, was not read.
- The start value of the wait timer for `6F` was not traced. With a start value of 0, `6F` ends at once.
- Whether the talk command turns the player before the event starts was not read. The packet handlers `f_100a0200` and `f_100a02d0` were not followed.
- Which actor `70` reads (`+2`) is inferred to be the script's NPC, from its use as the speaker in `f_100b2100`.
- How common the `1E`, `6F`, `70` start is among talk scripts was not counted.
