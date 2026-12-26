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
- The y shift stays near 6 px at every size.
- `a` is about 0.7 at the centre and lower toward the rim.

## What Kuluu implements

- The mesh is drawn with the world matrix `T(d, d, 0) * element`, where `d` is the op 0x32 offset. It samples the scene copy at the screen position each vertex has without that move.
- The element sorts by its view depth plus the generator's sort offset term, as every other element does.
- The mesh takes the generator's near-plane shift, as every other depth-sorted element does (`docs/particle-depth-offset-observations-20261221.json`). It then draws over the near side of the caster it stands in.
- Colour is the particle shader's textured stages with the copy as texture and copy alpha 0x80.
- A weighted-mesh template doubles its colour bytes. The draw halves them again: the reference draws with the authored bytes (measured gain 1.0).
- Weather, camera-relative and camera-space generators stay undrawn. The reference draws nothing for the Heat Wave mesh.

## Shift and order, from the draw call (implement-084c-w586 and w595, 2026-12-25)

- Static reading of the mesh draw `0x10043590`: the two floats of an identity matrix's translation x and y are set to the element field at `+0x1c0`, then multiplied onto the element world matrix.
- Barblizzard (DAT 2861 `dis0`, offset 0.1) live draw: the mesh's world translation is (0.045, 0.084, -4.443), the unshifted draws at the same place have (0, 0.107, -4.443), and the world x and y rows are (0.342, 0.111) and (0.111, -0.342). `0.1 * (x + y)` is (0.0453, -0.0231).
- The same frame draws the copy and the mesh after every other effect at that place. DAT 2861 `dis0` has sort offset -0.6 and its siblings -0.3 to -0.5; DAT 2860 `dis0` has -1.2.
- This replaces an earlier fit of 2 times the offset along local x only. That fit reproduced the Barfire x shifts above if the visible radius equals the mesh radius (2 units for `mor1`); the draw call gives about half of them in that case, and it also gives the y shift. The element rolls (op 0x0B, z -0.014 per frame), and the visible radius was not measured against the mesh radius. A Barfire draw log that reads the mesh world translation settles it.

## Depth, from the draw log (implement-084c-w635, 2026-12-26)

The logged projection of each draw gives its near plane.

| Draw | Near plane | View depth |
| --- | --- | --- |
| Opaque zone and actor draws | 0.100000 | - |
| Barblizzard sphere textures | 0.107359 | 4.443 |
| Barblizzard screen-copy mesh, two frames | 0.108771 and 0.108749 | 4.443 and 4.466 |

- The mesh therefore depth-tests as opaque geometry 0.36 yalms nearer than its centre, and the sphere textures 0.30 yalms nearer.
- The two moves have the ratio 1.2 of the authored offsets (-0.6 and -0.5). Both are 0.74 times the size that the recorded offset rule predicts. The reason is not known.
- Static reading of `0x10043590`: the scene copy and the mesh draw are both inside the draw routine of one element, so each element takes its own copy. Kuluu takes one copy for all live elements of a generator, so a lens that overlaps an older one does not hold the older one's picture.

## Not covered

- Paralyze (2858) and Bind (3058) on a mob were not captured. Their draws use this pass.
- The draw call's y shift follows the element scale and roll. It was not compared with the near-constant 6 px above.
