# Sun-glow sheet chart

Read from game 30261102_0 with `scripts/reference_function.py`, and from the zone 61 DAT `ROM4/0/14.DAT`.

## Mount Zhayolm lf02 glow sheets

Scenario: `Mount Zhayolm lf02 sun-glow sheet texture-stage colour and alpha at dusk (reference draw log)`.

### Question

The glow sheets `sun2`, `sun3` and `sun4` in `weat/suny/lf02` use the untextured mesh `sunl`. How do the vertex colour and the sheet colour give the drawn colour and alpha?

### Rule

D is the vertex colour, F is the sheet colour. All values are 0 to 1, on stored bytes.

- `sunl` exists in that directory as a D3m mesh and as an MMB. The client takes the D3m first, and doubles its vertex colours once, with a clamp at 1.
- Colour: 2 x D x F, for all three sheets.
- Alpha for `sun3` and `sun4` (blend byte 0x48, additive): 4 x D x F.
- Alpha for `sun2` (blend byte 0x44, alpha blend): 2 x D x F. An F alpha byte of 0x7F or more counts as 0xFF first.
- The mesh has no texture, so there is one stage.

### Values

- The D3m has 96 triangles. Its largest vertex values are 88 for colour and 62 for alpha, before the doubling.
- The MMB copy holds the doubled values, within one step, for the vertices that were compared. So either copy gives the same D.
- `sun2`: start colour alpha 0x80, multiplied by its day track `tmt3`. The track peaks at 0.948 near 17:54, so F alpha stays below 0x7F all day.
  The largest `sun2` alpha is then 0.46. A 4x scale would give 0.92.
- `tmt3` is 0 before 15:24 and after 20:20.

### Where it was read

Draw functions `f_10040240` and `f_100406dd` (blend byte tests at `0x10040240`, `0x100402da`, `0x100406dd`, `0x10040769`).
Stage lists: normal `0x10353348` and `0x103536B8`, alpha override `0x103533B4` and `0x10353724`.
Mesh order and vertex doubling: `docs/particle-mesh-stage-tables-observations-20261129.json`.

### Unknowns

- No draw log of these sheets was taken. The stage lists were read, not seen in use.
- How much the change moves the sky bands. The matched dusk rows were scored with the 4x alpha.
- The step at which the client rounds D and F to bytes.
