# Sound elements: rail position, height rule and no far cut-off

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000). No client ran.
Counts: `artifacts/implement-2d89-w287/scan.py` and `scan.json`, over the installed files.

## Rail position, height rule and audible floor of a sound

Scenario: `Zone and event sounds with a rail position, a changed height rule or no far cut-off (creation 0x6B, 0x92, 0x9E, 0x8A)`.

### Question

Which point of a rail does the sound take, and how often?
What do the two height commands do to the distance, and what is the lowest level of a sound with `0x8A`?

### Rule: the rail (creation 0x6B)

- The command names a rail resource (chunk kind `0x4A`). The sound takes its place from the rail at every update of the element.
  The base position of the generator is not used. Without the resource the sound stays at the base position.
- The listener is the camera eye, not the character.
- A rail is a list of segments between two points. Each point has a position and a radius. The segments are straight; there is no curve.
- For each segment, take the nearest point on it and the radius there, which runs linearly between the two ends.
  Move the point to the eye by the radius. Inside the radius the point is at the eye.
- The segment with the least remaining distance gives the place of the sound. The near and far distances then apply to it as usual.
- A segment without a length applies no radius.
- 217 generators in 123 zone files use a rail. All start with the zone and are not attached.
  162 find the rail in their own directory, 52 in another directory of the file, and 3 find none.

### Layout: rail resource

- Offsets are from the start of the chunk body. The dword at `+0x10` is the offset of the points, and `+0x14` that of the segments.
- Each table starts with its count and holds its entries from `+0x10`.
- A point has 32 bytes: x, y, z and radius as floats, and 16 bytes that were not read.
- A segment is two dwords. The low 24 bits are the index of the point. Three rails set flags in the high byte.
- All 240 rails of the zone files fit this layout. The radii are 1 to 60 yalms.

### Rule: the height difference (creation 0x92 and 0x9E)

- The distance is `sqrt(dx*dx + (w*dy)*(w*dy) + dz*dz)`, from the camera eye to the sound.
- `w` is 3 for an attached sound and 1 for an unattached one.
- `0x92` makes `w` 1. On an unattached sound it changes nothing (169 uses). On an attached sound it matters (207 uses).
- `0x9E` makes `w` 0, also on an unattached sound (85 uses). 21 of them are zone sounds, in zones 159, 176 and 211.

### Rule: no far cut-off (creation 0x8A)

- Beyond the far distance the volume index is 1 of 127, about 45 dB below full. The sound does not end.
- Without the command an index of 0 ends the sound.
- Behind the camera the index 1 truncates to 0. The sound stays silent and does not end.
- Only 19 event scene files use it (31004 to 31016 and others): the engine, gulls and propeller of the ships.

### Kuluu

- Before: a rail sound with a base position played from that fixed point. One without was dropped and silent.
  Every attached sound had `w` 3. No sound had the audible floor.
- `SoundRail` reads the rail, and a zone sound moves along it at each frame.
- `SoundGeneratorDef` holds the height weight and the audible floor. The zone sounds and the routine sounds use them.
- Difference: Kuluu keeps index 1 behind the camera too. That is not audible.
- The audible floor is not applied to zone sounds, because no zone file uses `0x8A`.

### Where it was read

- Creation of the rail link `0x100501C9`; update `0x100368B0`; search `0x10056160`; one segment `0x10055F60`.
- Height rule and distance: `0x10036C70`; commands at `0x10050291` (`0x92`), `0x100502B1` (`0x9E`) and `0x10050274` (`0x8A`).

### Where to hear it

- Rail: zone 4 (Bibiki Bay), directory `f_pa/effe/se`: `gake`, far 80, near 40, radius 10. Zone 1 (Phanauet Channel): `kawa`, far 80.
- `0x9E`: zone 159 (Temple of Uggalepih), `d_ug/effe/d_ug` generator `g001`, far 10, and `hi01`, far 15.

### Unknown

- The last 16 bytes of a rail point, and the flags in the high byte of a segment index.
