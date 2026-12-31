# Default chase frame chart

Read from game 30261102_0 by implement-5f9d-w59. The full record with function addresses, constants and citations is
[the static read](../default-chase-frame-static-read-implement-5f9d-w59-20261228.json).

## Default chase frame at a route end

Scenario: `Default chase frame substituted at a camera route end or invalid route: eye at locator 2 height, target at pivot height`.

### Question

Which eye and look-at point does the reference use for its default chase frame, and what draws that frame?

### When it is drawn

- A camera route with the flag "end at the current position" takes this frame as its end point.
- A camera chunk with no authored point applies this frame.
- Scheduler stage 0x58 writes this frame to the live camera.
- A route that reaches its end draws nothing from this rule.

### Rule

- Eye: 3.0 yalms behind the player along the facing direction, at the height of the player's above-head locator (locator 2).
  A mounted player's locator includes the rider rise.
- Look-at: the drawn position raised by 0.6 of the actor's box height, or by 1.2 when the actor has no box.
- In first person, the first-person eye and look rule replaces both points.
- With no player actor, the two route points stay as they were.
- The function sets no focal length; its caller does.

### Where it was read

`f_10021280`. Its callers are `f_1003c970` (chunk with no point), `f_1003cc80` (end flag) and the stage 0x58 case of
`f_10057fb0`.

### Installed data

The scan of 30261102_0 found no camera chunk with the end flag, none with no point, and no stage 0x58.
It read 52957 DAT files, 82664 camera chunks and 304287 scheduler chunks.
The scan is `artifacts/implement-2d89-w322/default-chase-route-scan.json`.

### Unknowns

- No trial drew this frame, and no installed data can draw it.
- How the live chase camera takes over after the substituted frame.
