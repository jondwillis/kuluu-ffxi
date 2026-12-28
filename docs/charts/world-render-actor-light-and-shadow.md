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

## Lights on an actor and a zone chunk

Scenario: `Point lights applied to one actor model and one zone chunk beside two lamps at night`.

### Question

Which light sources does the client give an actor draw, and which a zone chunk draw? How many at most, how are they
chosen, and what range and falloff does each point light get?

### Rule: actor draw

- An actor model draws with at most two lights: one directional light from the zone environment, and one point light.
- The point light reaches the device as a directional light. No point attenuation applies across the model.
- Its direction is from the lamp to the actor's position. Its colour is the lamp colour times `p / d²`.
  `d` is the distance from the lamp to the actor's position, and `p` is the lamp's falloff value. The factor is at most 10000.
- Candidates are the lights listed on the collision object under the actor, at most 4. They are not the nearest lamps in the zone.
- A candidate counts only when `d` is at most its range. Of those, the one with the largest `p / d²` wins; the others are ignored.
- A light whose 4-character id ends in `lgb` (bytes 2 to 4) is never given to an actor.
- The point light follows position at once. The directional light's colour and direction ease toward the new value by
  `0.4` per elapsed frame (capped at 1), each channel and axis apart. An actor that was not drawn takes the new value at once
  on its next draw: a new actor, or one that was out of view or had no model.
- The ambient does not ease. The ground shadow uses the new directional value, not the eased one.
- A ground query that finds no collision object changes nothing. The actor keeps the lamp list and area of its last successful query.
- One actor resource state clears all lights and uses a flat ambient of `0x70` grey.
- Some actor paths copy all five light sources and the ambient from a linked parent actor.

### Rule: zone chunk draw

- A zone object record draws with its own fixed list of at most 4 point lights, stored in the zone file.
- No distance test or sorting happens at draw time. The list order is the device light order.
- A light whose id starts with `c` is skipped, so a lamp can light actors only.
- The chunk also gets two directional environment lights. In two render modes it gets only one.
- Point lights are true point lights: colour is the lamp colour, range is the lamp's range, and attenuation is `p / d²`
  (constant and linear terms are 0, quadratic term is `1 / p`). With `p` at most 0 the light is black.
- The same chunk can therefore show 4 lamps while an actor beside it shows only one.

### Lamp values

- A zone light effect element registers a lamp under its 4-character id and updates it each frame. There are 256 slots.
- Position is the element position. Colour is the element colour, where byte `0x80` is 1.0.
- Range is the product of element fields `+0x19C` and `+0x1A8`.
- `p` is the product of `max(field +0x1A0, 0)`, field `+0x1A4` and field `+0x138`.
- The device light setter can multiply every colour by a global RGB factor and then cap each channel at 1.

### Inputs

- Zone file (MZB, version at least `0x12`): header `+0x18` points to 256 light entries of 76 bytes, id first.
  Object record (100 bytes) dwords `+0x54` to `+0x60` hold four 1-based entry numbers.
- Collision transform record bytes `+0xAC` to `+0xAF` hold four 1-based entry numbers for actors.
- Actor position, the environment light, and each lamp's current position, colour, range and `p`.

### Where it was read

- Actor selection: `f_100cb4e0`, called from the actor draw `f_100cbde0`. Selected lights: 4 records at `0x10458468`.
  Device set and enable: `f_1002a3b0`, `f_1002dc10`, wrapper `f_1000bf30`, colour factor `f_1000be50`.
- Actor sources: ground query result `f_1016a510` (bytes from `f_1016a980`), lamp resolve `f_10183070`, applied in `f_100a4ed0`
  (setter `f_100aaf70`, converter `f_100aafb0`). Directional: `f_100a57f0`, `f_1018cf70`, `f_1018a270`, setter `f_100aaf50`.
- Ease: `0x100cb740`-`0x100cb7bf`, factor `0x1032ef40` (0.4). Copy state: byte `+0xB0` with word `+0xB2` clear (`0x100cb6e9`).
  `+0xB0` is set where the draw is refused (`0x10082ec0`, `0x100ccf50`, `0x100cbe3c`, `0x100cc6a7`) and cleared after a draw (`0x100cce02`).
  Shadow light pointer: `0x100cb8bd`. Lamp list set on success only: `0x100a5331`-`0x100a53c9`, `0x100a542f`-`0x100a54c3`.
- Parent copy: `f_100c9330` and its siblings.
- Zone draw: `f_1017df90` (per object), directional setup in `f_1017cae0`, device indices `f_10179570`.
- Zone load: `f_1017aa00` (object records), `f_1017bca0` (light table), `f_10169520` (collision bytes).
- Lamp registry: `f_10179be0`, `f_10179b00`, `f_10179cf0`, `f_10179ab0`; effect element `f_10056390`, `f_10056400`.

### Unknowns

- What sets the global colour factor, and its usual value.
- The generator data behind element fields `+0x19C`, `+0x1A0`, `+0x1A4`, `+0x1A8` and `+0x138`.
- How often the client refreshes an idle actor's ground query. One path waits more than 120 updates.
- Which zones or chunks use the one-directional modes.
- The other zone draw variants (`f_1017f3f0`, `f_10185370`) read the same four numbers but were not followed.
- Meshes of one type pass the four lamps to shader constants; its falloff math was not followed.
- Whether the host runtime's device applies range and attenuation as the original does.
- The environment colour and direction values, and ambient, were not followed.
