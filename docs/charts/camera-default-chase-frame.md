# Default chase frame chart

Read from game 30261102_0 by implement-5f9d-w59. The full record with function addresses, constants and citations is
[the static read](../default-chase-frame-static-read-implement-5f9d-w59-20261228.json).

## Default chase frame at a route end

Scenario: `Default chase frame substituted at a camera route end or invalid route: eye at locator 2 height, target at pivot height`.

### Question

Which eye and look-at point does the reference use when a camera route ends on the default chase frame, or when the route is invalid?

### Rule

- Eye: 3.0 yalms behind the player along the facing direction, at the height of the player's above-head locator (locator 2).
  A mounted player's locator includes the rider rise.
- Look-at: the drawn position raised by 0.6 of the actor's box height, or by 1.2 when the actor has no box.
- In first person, the first-person eye and look rule replaces both points.
- With no player actor, the two route points stay as they were.
- The function sets no focal length; its caller does.

### Where it was read

`f_10021280`, called from the route task apply functions `f_1003c970` and `f_1003cc80`.

### Unknowns

- No trial ran a route that ends this way.
- The installed camera data never uses the "end at the current position" flag, so the event that shows this frame is not known.
- How the live chase camera takes over after the substituted frame.
