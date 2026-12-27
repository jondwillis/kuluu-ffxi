# Effect routine position proxy

Static chart, game 30261102_0 (`build/reference-november` translation). No trial.

## Command 0x23 position proxy

Question: after routine command 0x23 makes a position proxy, does it stay or follow?
What does it copy, what ends it, and do attached generators move with it?

Scope. Command 0x23 stands in for the routine's second actor (the target slot). Command 0x22 does the same for the first.
Nothing happens when that slot holds no actor. A slot that already holds a proxy is read as the real actor behind it.

At creation the proxy copies from that actor:

- position (x, y, z) and rotation (the actor's four-component rotation, heading included)
- the three actor values read by vtable slots 0x98, 0xa0 and 0x9c
- 48 reference points, as world positions in the pose of that moment

Then the routine holds the proxy in place of the actor. Effects that this routine had already started on that slot move to it too.

After creation the proxy is not static. Once per frame:

- Position follows the actor's position on all three axes, height included.
- No joint is followed. The 48 points shift by the actor's displacement only. They keep the creation pose and do not animate or turn.
- Rotation is never copied again. The proxy keeps the creation heading when the actor turns.

Related commands, same object:

| Commands (first, second actor) | Proxy |
|---|---|
| 0x22, 0x23 | follows x, y, z |
| 0x9C, 0x9D | follows x and z; height is fixed at the command's parameter |
| 0x15, 0x16 | never updated; stays where it was made |
| 0x17, 0x18 | puts the real actor back in the slot and moves this routine's effects back |

Attached generators. Effects of the routine read the proxy instead of the actor, so their actor position is the proxy's.
A generator that reads that position each frame therefore moves with the actor, without the animation and turning.
Whether it reads it each frame is the generator's own attach rule, which this chart did not follow.

End. Command 0x17/0x18 releases the routine's hold, and so does the end of the routine.
The proxy is destroyed once no routine holds it and no effect is bound to it. It has no timer of its own.
An effect that outlives the routine keeps the proxy alive and still following.
Removal of the real actor also destroys the proxy at once, through the proxy's reference on that actor.

Read:

- Dispatcher 0x10057fb0, jump table 0x1005dc1c: 0x22/0x23 at 0x1005892b, 0x9C/0x9D at 0x100589e2, 0x15/0x16 at 0x10058acd,
  0x17 at 0x10058b9e, 0x18 at 0x10058c08.
- Unwrapping getters 0x10062770, 0x100627d0; slot replacement 0x10062830, 0x10062880; effect rebinding 0x10062d50.
- Proxy: constructor 0x100abea0, vtable 0x10330938, update 0x100ac0f0 (slot 0x20), fixed height 0x100ac290.
- Frame list: 0x100749f0, 0x100750b0, walked by 0x10074c30 through 0x10075000.
- Actor reference points: 0x100acab0 (vtable 0x10330d58); index 4 is the actor position.
- Actor removal: 0x10082B10 walks both reference lists (0x1003b5e0, 0x1003b610); proxy reference slots 0x100abd50, 0x100abd70.
- Release: routine destructor 0x100574a0; proxy self-destruction 0x100ac010, 0x100ac070, 0x100ac0b0.
- Slot order: a one-actor routine fills only the first slot (0x10043bb0).

Unknowns:

- Whether each generator attach mode re-reads the position per frame or latches it at spawn.
- Whether the proxy updates before or after the actor in a frame (a one-frame lag is possible).
- When the frame list skips an entry (its halfword at 0x22 is nonzero).
- The meaning of the three values from slots 0x98 to 0xa0. The base actor getters return a constant.
- Which game actor fills the second slot for a given action or packet.

## Commands 0x9C and 0x9D fixed-height proxy

Question: what do routine commands 0x9C (first actor) and 0x9D (second actor) show?

They make the same proxy as 0x22 and 0x23, then change its height:

- The proxy's height, and the height of all 48 reference points, become the command's float parameter (at byte 8).
- Height is no longer followed. X and Z still follow the actor each frame.
- Rotation and the reference points' horizontal offsets keep the creation pose. They do not turn or animate with the actor.
- Effects that the routine had already started on that actor move to the proxy.
- It ends as the 0x23 proxy does.

Read: 0x100589e2 (0x9C), 0x10058a5c (0x9D), 0x100ac290; the addresses of the section above.

Unknowns:

- Whether each generator attach mode re-reads the proxy each frame.
