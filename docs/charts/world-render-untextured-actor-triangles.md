# Untextured triangles of an actor mesh

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000) and from the DAT files of the same install.
No client ran.

Scenario: `Untextured triangles of an actor mesh, and models that hold nothing else (elementals)`.

## Question

A skeletal mesh (DAT chunk `0x2A`) can hold triangles with one colour and no texture: the records `0x43` (list) and `0x4353` (strip).
Does any draw of the client use them? What shows for a model that holds nothing else?

## Rule

- The client never draws these triangles. Every reader of the record stream steps over them, with one exception that draws nothing.
- No step turns them into other triangles. The built vertex and index buffers hold textured triangles only.
- A mesh without textured triangles gets no buffers. Its state then stays at "nothing to build".
- The shadow and every other pass that draws the mesh use the same draw function or the same buffers.
- The exception: a cloth mesh counts their vertices when it computes its smooth normals. No shipped cloth mesh has such records.
- A model that holds nothing else shows only what its routines start: particles, and the name plate.
  Selection uses the box of the skeleton file, not the triangles.

## Where it was read

A search for reads of the instruction pointer (`+0x36` of the mesh body) gave every reader:

| Function | Use | Records `0x43` and `0x4353` |
| --- | --- | --- |
| `f_1002dc10` | draw of an ordinary mesh | stepped over (`0x1002eba7`, `0x1002ebb7`) |
| `f_100224d0` | draw of a cloth mesh | stepped over (`0x10022da9`, `0x10022dbb`) |
| `f_1002cb80` | count of the vertices to build | not counted (`0x1002cc59`, `0x1002cc68`) |
| `f_1002ce20` | index and coordinate buffers | stepped over (`0x1002d041`, `0x1002d053`) |
| `f_1002d9a0`, from `f_1002d980` | second walk over the textured triangles | stepped over (`0x1002da12`, `0x1002da21`) |
| `f_10024900` | smooth normals of a cloth mesh | read (`f_10024a70`, `f_10024c50`) |
| `f_1002d880`, `f_1002d8f0`, `f_100223e0`, `f_10022470` | pointer set-up at load and unload | not read |

- The state machine of the build is `f_1002c990`. A count of 0 selects state 7 (`0x1002ca3f`).
- Both draw forms, from the built buffers and from the record stream, share the step at `0x1002eba7`.

## Data layout

- `0x43`: u16 opcode, u16 triangle count, then 10 bytes for each triangle: three u16 vertex indices and a BGRA colour.
- `0x4353`: u16 opcode, u16 triangle count, three u16 indices, a BGRA colour, then one u16 index for each further triangle.

## Shipped files

All files of the NPC models 0 to 4095 and all equipment files of the eleven race rows.

- Models with untextured triangles only: 8, 9, 10, 12 to 15, the same seven plus 428 (436 to 438, 440 to 443), and 524.
  - 8 to 15 are the elementals. Each has 9 or 11 such triangles, a skeleton, motions, and 14 to 26 generators. Model 11 also has textured triangles.
  - 524 has 3 triangles, no motion and no generator. So the client draws nothing for it.
- 111 other NPC models mix a few with their textured triangles. Most have 1 to 12. Models 30, 2610 and 2611 have 714, model 1073 has 288, and 384 to 387 have 36.
- No equipment file holds them alone. 157 equipment entries mix 1 to 12 of them with their textured triangles.
- LSB uses model 8 (`Element`, Beaucedine Glacier), 14 (three actors in Windurst Waters [S]) and 524 (20 actors, such as Woh Gates), nearly all for events only.
  Mobs that spawn from its database were not searched.

## Kuluu

Kuluu drew these triangles with their own colour. So a few flat triangles stood inside each elemental.
Now it makes no drawn part of them (`prepare_actor_parts`), uncompiled. The parser still reads them.

Check script: `build/implement-2d89/checks/g606_untextured.py`.

## Unknowns

- The picture. No client was looked at for this.
- What `f_1002d9a0` builds from the textured triangles.
