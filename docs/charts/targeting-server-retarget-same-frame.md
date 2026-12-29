# Server retarget chart

Read from game 30261102_0 (`scripts/reference_function.py`, image base 0x10000000). No client run checked these rules.

## Server retarget and own selection in one frame

Scenario: `targeting: a server retarget (0x058) and the player's own target selection arriving in the same frame`.

### Question

What does the s2c 0x058 handler write, when, and what makes it skip?
Does packet receive run before or after the target input in one frame? Which target stays, and what trace does the loser leave?

### Rule

What 0x058 does:

- The handler sets the target at once, inside the packet walk. It uses the same setter as the player's own selection.
- It does nothing in these cases:
  - The packet's `UniqueNo` is not the player's own id, or the player has no actor record.
  - `AssistNo` is 0, or no loaded actor (flag bit 9 of `+0x120`) has that id.
  - The actor's type byte (`+0xEE`) is not 0, 2, 6, 7 or 1. Type 1 also needs bit 13 of `+0x120`.
- An unknown id is not kept for later. A target that loads after the packet is not selected.
- It ignores the input lock that stops the player's own selection (`0x10087070`). It does not test distance.
- It does not read the packet's `ActIndex`. It searches by id.
- While a sub-target cursor is open, it writes the held main target, not the cursor.
  The cursor stays. When the cursor closes, the held target becomes the target, if a target existed when the cursor opened.
- When the new target differs from the old one, any target lock ends.
- It then locks on to the target again when both of these are true:
  - Bit 13 of the actor's `+0x120` is set, or `+0x1FF` of both the player and the actor is 8 or 9.
  - The automatic lock byte (`+0x51` of the target object) is set. Option id 7 with value 0 sets it.
  The usual lock conditions apply too: not in the player's modes 2 and 3 (`+0x170`), and not on the player.
- The handler itself sends no packet.

Order in one frame:

- The frame function first runs the game tick, then the network step, one after the other in one call.
- The game tick polls the devices and then runs the target object. This reads the target key actions from a 17-row key table.
- The windows, the macro palette and the command lines of `f_101acd40` also run in the tick, after the target object.
- The network step reads the datagrams and calls the handler of each sub-packet directly.
- The window message pump runs after that call and before the next frame.

Result when both fall in one frame:

- The player's selection is written first. The 0x058 target then overwrites it. The server's target is left at the end of the frame.
- The player's selection wins only when it runs in a later tick or in the message pump that follows.
- With a sub-target cursor open, both stay: the key moves the cursor, and 0x058 changes the held target.
- With the target lock on and no cursor, the target keys, other than confirm, change nothing.
  Then there is no conflict.

Trace of the overwritten selection:

- The setter plays a sound for a real change: `0010` when a target was replaced, `0009` when there was none.
  A target key plays `0010` once more after the setter. So the overwritten selection has started its sound.
- The 0x058 write then plays its own `0010`, because it replaces another target. If both name the same actor, it plays none.
- The selection by key sends no packet of its own.
- A lock-on does not survive from the overwritten target. A lock exists afterwards only when the 0x058 rule above sets it.
- No later step puts the overwritten target back.

### Inputs

`UniqueNo` (+4), `AssistNo` (+8), the actor table, the cursor state, the lock bits, the automatic lock byte,
and the frame in which each input arrives.

### Where it was read

- Registration `0x100946EE` in `f_10094190`. Handler `f_1009fed0`. Setter `f_10159230`, then `f_10159110`. Slot write `f_1015ac30`.
- Cursor slot choice `0x10159179` to `0x1015918C`. Cursor open `f_1015aa10`, restore `f_1015a610`.
- Lock change `f_10158c30`. Lock end after a change `0x10159206`. Option `0x101AC40C`.
- Message loop `f_10001520`. Frame function `f_10001b50`: tick `f_10011a00` at `0x10001B74`, network step `f_100daf30` at `0x10001BA1`.
- Tick: device update `0x1001287B`, target object `f_10158f90` at `0x1001289A`, windows from `0x100128B4`.
- Target keys: `f_10159bc0`, key table `0x10372F28`, selection `f_10159dc0`. Its lock test is `0x10159DC8` to `0x10159DEA`.
- Network: `f_100daf30` through `f_100f9ea0` or `f_100f9ec0` to `f_100fa2d0` or `f_100fa5f0`, then `f_100fa710`. Handler call `0x100FA975`.
- Sounds `f_10037dd0` and `f_10037d70`. `/target` is command id 0x17, handler `f_1007a150`.
- The host wraps `f_100fa2d0` (`frame_net` in `host/frame.c`). With its uncapped mode it runs that step 30 times a second at most.
  A frame between two steps handles no packet. The order inside a frame does not change.

### Unknowns

- Which path a typed `/target` line takes. The tick runs command lines, and the character message (`f_10007860`) can also run one.
  In the second case the line runs after the network step, so it would win over the packet of the frame before it.
- Which physical key gives each row of the key table. Tab and the F-keys were not traced from the device to a row.
- How a mouse click on an actor in the world reaches the setter. Its call was not followed. A click handled in the tick loses as a key does.
- Whether c2s 0x015 of that tick carries the overwritten target. `f_100983f0` writes the current target index at `+0x16`, during the tick.
  Its order against the target object was not followed.
- Whether both sounds are heard, or the second one cuts the first.
- The names of the actor type bytes and of bit 13.
- Option id 7 is Config, Gameplay, Auto-target during battle; 0 is ON
  (`docs/targeting-attacker-config-off-reference-observation-20261220.json`). Its effect on a 0x058 lock has no trial.
- What the target object does on the next tick with a target out of range. It has a validity test with the limit 50.
