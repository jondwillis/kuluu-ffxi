# World render: indoor sky

Read from game 30261102_0 (the build 2026-11-02 translation). No client ran for this chart.

## Indoor background colour

### Question

A zone environment record holds a colour at bytes 76 to 78, a byte at 94, and the sky dome ring colours.
When byte 94 is above 2, which colour fills the background of an indoor zone?
Does byte 94, an indoor flag, or both make the choice? Does the dome draw, and is the colour blended over time?

### Rule

Byte 94 alone makes the choice. The sky step tests no indoor flag of the zone or the record.

Byte 94 is the number of segments around the dome. Each frame, for the zone's current blended record:

| Byte 94 | Dome | Background (Clear) colour |
| --- | --- | --- |
| 0, 1 or 2 | not drawn | bytes 76 to 78 (red, green, blue) |
| 3 or more | drawn | sky ring 0, bytes 108 to 110 |

- With byte 94 above 2, the client first stores bytes 76 to 78 as the Clear colour. After it draws the dome, it stores ring 0 over them.
  So bytes 76 to 78 are never on screen in that case, indoors or outdoors.
- The Clear runs at the start of a frame, before the sky step. It uses the colour that the previous frame stored last.
- The dome has eight ring colours at bytes 108 to 139 (four bytes each) and eight ring heights at bytes 140 to 171 (floats).
  Its lowest band starts at ring 0's height with ring 0's colour. Below that height the Clear shows, in the same colour, so no edge is expected.
- All of these are blended by one weight between the two records around the current Vana'diel time: bytes 76 to 78, byte 94, ring colours, and ring heights.
  Each colour channel is a linear blend, and the change from the earlier value is cut to an integer.
  A weather change blends the old and the new weather's results again, in the same way.
- Byte 94 is blended before the test. Between a record with 0 and a record with 16, the dome starts when the blended value reaches 3.
  At that point the background changes from the blended bytes 76 to 78 to the blended ring 0.
- Bit 0 of the record's first word selects how the two light blocks are read (a direction or a colour). The sky step does not read it.

### Inputs

The two environment records around the current time, the time, and the weather fade weight.

### Where read

- Record choice and time weight: `f_1018b910`. Weather fade: `f_1018c3b0`.
- Record blend: `f_1018aa60`, which hands byte 76 onward to `f_1018af50`. Colour blend `f_1018ad20`, byte blend `f_1018ae40`.
- The blended record goes to the zone object (offset 0x18) in `f_10189690`, called from `f_10188a70`.
- Sky step `f_1003db60`, called from `f_1018ce30`: first store at `0x1003db9b`, byte 94 test at `0x1003dba6`, ring 0 store at `0x1003dd14`.
- Dome bands: `f_1003d640`. Ring colours change byte order in `f_1003e280`, and the ring 0 store reverses it again.
- Clear colour store: `f_10014d90`, `f_10014db0` (renderer offset 0x308).
- Clear: `f_10011a00` at `0x10011b55`, then `f_1000a390` and `f_100096b0` (device method offset 0x90). The sky step follows at `0x10011c97`.
- Flag bit 0: `f_10189760`.
- `f_1003d9a0` is a second form of the sky step with the same test and order. No caller was found.

### Scan of the installed records

`docs/indoor-sky-colour-scan-survey-1bba-w4-20261228.json` lists the records where the two colours differ by 26 or more of 255.
One indoor zone has them for the main zone record: Sealions Den (32), in weathers `fine`, `rain` and `squl`.
Bytes 76 to 78 are black there. In `fine` at 05:30 and 06:30, ring 0 is 221, 215, 168.
Ten other zones have such indoor records only in child area directories, which the sky step does not read.

### Unknowns

- What the zone geometry leaves visible of the dome or the background in a given indoor zone.
- Which record a sub-area interior uses for the background. The sky step reads the main zone object only.
- Whether another pass clears or covers the scene between the Clear and the sky step.
