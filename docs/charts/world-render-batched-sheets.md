# World render: particle sheet quad orientation

Charted 2026-12-27 from the game build 2026-11-02 translation. No client ran.

## Setup words 0x0004 and 0x0000

Question: with setup word 0x0004 or 0x0000, how is a particle quad oriented at two camera yaws?

### Rule

The setup word is the 32-bit value at offset 4 of the particle setup command; the element keeps it (1004e8d0, element offset 0x10C).
Neither value turns the quad toward the camera. Its orientation is the particle's own scale and rotation, in world axes.
So two camera yaws show the same quad from two directions, and a flat quad narrows as the camera turns along its plane.

The bits that decide this:

| Bits | Effect | 0x0004 | 0x0000 |
| --- | --- | --- | --- |
| 0x1 without any of 0x1C0 | the quad faces the camera | no | no |
| 0x1C0 (values 1 to 3) | a facing rotation is applied after the particle's own rotation (10045190) | none | none |
| 0x4 | positions are measured from the camera eye | yes | no |
| 0x8, with 0x4 | the element is attached to the camera | no | no |

- 0x0004: the particle's position is added to the eye position, so the field of particles follows the camera when it moves.
  The quad's axes stay world axes (10045d40, 10044f10: the view rotation without its translation).
- 0x0000: the position is an ordinary world position under the generator. The axes are world axes.
  When the element is linked to a parent, the parent's matrix rotates it too (10045d40).

The element update (10045bb0) builds the particle's matrix from its scale and three rotation angles (10044d40), then calls 10045190.
10045190 adds a rotation only when the 0x1C0 field is not zero. The draw (10046070) takes its world matrix from 10045d40.

### Inputs

The setup word, the particle's scale and rotation, its generator or parent, the camera eye (0x0004 only).

### Read

1004e8d0, 10044d40, 10044f10, 10045190, 10045bb0, 10045c50, 10045d40, 10046070, 1006a180 (the view matrices), 1004a980 (the eye offset for bit 0x4).

### Unknowns

- No separate batched draw path was found. The rule covers the per-element matrix; the sheet element's own draw (vtable slot 0x48) was not read.
- The DAT records of the Ifrit's Cauldron rain sheet and the crab `tm05` sheet were not decoded to confirm their words.
- The other setup bits (13, 14, 17, 22, 27) select other frames; they are clear in these two values.
- The rotation angle order bit (0x200) and the parent link's source were not followed.
