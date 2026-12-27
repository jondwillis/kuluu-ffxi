# Actor light and shadow charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Actor shadow on another actor

Scenario: `Actor shadow receive seen from the receiver's lit side, with a reference draw log`.

### Question

When one actor stands in another actor's projected shadow, does the client draw that shadow on the receiving actor,
or only on zone geometry? Which receiver list or test decides it?

### Rule

- The client draws an actor's shadow only on zone collision triangles, or as one flat quad. No actor mesh is a receiver.
- So a standing actor gets no projected copy of another actor's shadow on its body, seen from either side.
- Each actor model draws its own shadow immediately after its own meshes. There is no shared shadow pass or actor receiver list.
- Projected shadow: the client walks the zone's collision grid in the cells next to the casting actor (3 by 3).
  It draws the collision triangles listed there with the shadow texture. Depth test hides the parts behind nearer pixels.
- A listed collision mesh is skipped when its 16-bit flag word at mesh header `+0xE` is not zero.
- A grid entry is skipped when the key at its transform `+0xBC` equals the zone map's value at `+0x17C`.
- Two projected methods use this walk: the rendered silhouette and a prepared texture. The third method draws one flat quad.
- The quad has no receiver list. It is depth tested only, so it is not laid onto any surface.
- The client's shadow mode picks the method: silhouette, texture within a distance of 20 and quad beyond it, quad, or none.
- The projected draws do not write depth. They use a depth bias toward the camera (D3D render state 47, or a changed projection).

### Inputs

- Casting actor's position, shadow mode and distance value; the zone's collision grid and mesh flags.

### Where it was read

- Model draw, meshes then shadow: `f_1002b6e0` (shadow call at its end), called from `f_100cbde0`.
- Method choice by mode word `0x1045c92a`: `f_10033da0`; mode writers in `f_100cbde0` (`0x100cc06c`-`0x100cc186`, `0x100cc2dc`).
- Silhouette: `f_10187270` (render target filled by `f_10033800`). Texture: `f_101865b0`. Quad: `f_10186260`.
- Collision grid accessor: `f_10168f10` (map object at renderer `+0x178`). Distance limit 20: `0x1032ace0`.

### Unknowns

- Whether the depth bias lets a shadow triangle show over the feet or hem of an actor drawn earlier.
- Whether the flat quad can cover part of another actor that crosses its plane.
- The meaning of the mesh flag word and of the skipped transform key.
- Which actors and shadow settings select each mode.
- No reference draw log was captured. The scenario's draw order was read statically.
