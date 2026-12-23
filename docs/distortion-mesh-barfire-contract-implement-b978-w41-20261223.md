# Distortion-model mesh draw: Barfire contract

Worker implement-b978-w41, 2026-12-23. Bead `kuluu-next-fk50.31.2`.
Reference pin 4cb22de, game 30261102_0, baseline profile, 1280x720, `--timing`. Shared LSB server, Zeruhn Mines bridge `!pos -107.3 -1.32 18.3 172`, RDM99 Surveyfivr.
Evidence: `FFXI_DRAWLOG` frames with render-target dumps (`<path>.at`) and control-port screenshots. Frames in `artifacts/implement-b978-w41/dist-20261223/`.

## Draw sequence

Barfire 2860 generator `dis0` links the weighted mesh `mor1` (chunk kind 0x25), initial scale 0.1, blend byte 0x44, op 0x32 offset 0.15. Two elements live at once.
Each element draws:

1. A copy of the whole scene into a 256x256 target (return `1004360e`, in the routine at `0x10043590`). Blend off.
2. The mesh, textured with that copy (return `100436a9`). Blend SRCALPHA/INVSRCALPHA, depth test, no depth write. Stage 0 is MODULATE2X of texture and diffuse. Stage 1 is MODULATE2X with the texture factor.

The copy happens at the element's place in the effect draw order, as for the ring class.

## Appearance, measured on the render-target dumps

Fitting `after = (1 - a) * before + a * before(x + d)` over windows of one mesh draw leaves a residual of 3 to 11 levels of 255 in most frames. A zero shift leaves about three times more.

- Colour gain is 1.0 within 1 percent. The copy keeps its own brightness.
- `d` is a uniform screen shift across the whole mesh. The picture is displaced, not mapped by the mesh UVs.
- The pixel shows the scene from left of itself: the mesh is drawn right of the place it samples.
- The x shift grows with the element size: 8, 14, 18 and 26 px for visible radii of 51, 104, 143 and 125 px (the last one fading).
- The y shift stays near 6 px at every size. Kuluu does not model it.
- `a` is about 0.7 at the centre and lower toward the rim.

## What Kuluu implements

- The mesh triangles are drawn moved along the element's local x. They sample the scene copy at the screen position they have without that move.
- The local shift is 2 times the op 0x32 offset. This gain is fitted to the shifts above, not traced.
- Colour is the particle shader's textured stages with the copy as texture and copy alpha 0x80.
- A weighted-mesh template doubles its colour bytes. The draw halves them again: the reference draws with the authored bytes (measured gain 1.0).
- Weather, camera-relative and camera-space generators stay undrawn. The reference draws nothing for the Heat Wave mesh.

## Not covered

- Paralyze (2858) and Bind (3058) on a mob were not captured. Their draws use this pass.
- The fit does not explain the constant y shift.
