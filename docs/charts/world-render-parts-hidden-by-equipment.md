# Parts of an actor hidden by equipment

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000) and from the DAT files of the same install.
No client ran. A stored paired picture agrees for one case: the hood of an NPC in zone 94, event 174 (model 172, file 1472).

Scenario: `Hair and body parts hidden under worn equipment and hoods`.

## Question

Which parts of the meshes of an actor does the client leave out under equipment?

## Rule

- A skeletal mesh (DAT chunk `0x2A`) has an occlude byte in its header. It hides part classes on the whole actor.
- A material record in a mesh has a part class. The class holds for the triangles up to the next record.
- A triangle does not draw when any mesh of the actor hides its class. The other file or slot of that mesh does not matter.

| Occlude byte | Hidden part classes |
| --- | --- |
| `0x02` | 1 |
| `0x03` | 1, 2 |
| `0x04` | 1, 2, 3 |
| `0x05` | 1, 2, 3, 4, 8 |
| `0x06` | 1, 2, 3, 8 |
| `0x12` | 5 |
| `0x22` | 7 |
| `0x32` | 6 |
| any other | none |

- The hidden classes of all meshes add up. The bytes are not levels: `0x06` hides less than `0x05`.
- Class 0 always draws. So do the triangles before the first material record of a mesh.
- The class is the low four bits of the class byte. The client ignores the high bits.
- Class 8 is not in the files. The client makes it from the part mark, a 16-bit word in the same record:
  - The mesh must have a record of class 1, 2, 3 or 4.
  - Each record of that mesh with a part mark other than 0 then takes class 8. Its own class no longer counts.
- A cloth mesh tests the class of its records, without the part mark. Its own occlude byte hides nothing.
- A mesh without textured triangles hides nothing.
- The rule has no test of the race, the equipment slot, the view, or the kind of actor. No mesh hides another whole mesh.
  The race and the slot count only through the files that they select.

### Time

- A mesh hides its classes when it draws for the first time. A mesh that is still loading, or switched off, hides nothing yet.
- The draw follows the order of the parts of the body. So hair that draws before a new head piece can show for one frame.
- The body object keeps the hidden classes. Only the construction of a body object clears them.
- A changed equipment model builds a new body object, so hair comes back after a hood is removed:
  - The look update compares each model word with the one it holds. A word that differs sets the bit of its slot in entity `+0xF4`.
  - The next entity pass deletes the body when `+0xF4` is not 0, clears the word, and builds a body from the new look.
  - The pass waits while the character is busy. The bits stay set, and the old body with its hidden classes stays too.

## Data layout

- Mesh body: `+0x02` kind (low seven bits: 0 ordinary, 1 cloth), `+0x03` occlude byte, `+0x06` u32 offset of the instructions in 16-bit words.
- Material record: opcode `0x8010`, then 44 bytes. The class byte is at `+0x0D` and the part mark is at `+0x1C` (u16) of those bytes.

## Where it was read

- Draw of an ordinary mesh `f_1002dc10`: occlude byte from `0x1002dfaa`, tables `0x1002f0f8` and `0x1002f0d4`, the eight cases `0x1002dfc8` to `0x1002e073`.
- Class test of a record: `0x1002e0bb` to `0x1002e0f3`. Triangles left out: `0x1002e6c2`, `0x1002e7ea`, `0x1002ebe0`, `0x1002ecf5`.
- Part mark: preparation of a mesh `f_1002cb80` (`0x1002cbc6` to `0x1002cc15`), then `0x1002e0ca` to `0x1002e0d4` in the draw.
- Cloth mesh `f_100224d0`: class test `0x1002265d` to `0x1002267d`. Choice of the mesh kind: `f_10029f70`.
- Hidden classes: nine bytes at `+0xA8` of the model part of the body, cleared in `f_1002b4b0`.
- New body on a changed look: look words `f_1009afe0` (`0x1009b069`, `0x1009b258`), deletion `f_10095dd0`, busy test `f_10095850`,
  removal `f_10092900`, build `f_1008f740`. The body constructors (`f_100c52a0`, `f_100c5560`, `f_100c56e0`, `f_100c5880`, `f_100c59b0`) call `f_1002b4b0`.
- Order: model draw `f_1002b6e0`, parts `f_1002c360`, meshes of one part `f_1002a3b0`.

## Shipped files

All files of the NPC models 0 to 4095 and all equipment files of the eleven race rows of the equipment table.

- The head slot has the bytes `0x02` to `0x06`. Of the other bytes with an effect, the body has mostly `0x12`, the legs `0x22` and the feet `0x32`.
- In the equipment files, class 1 to 4 parts are in the face files only. Class 5 parts are mostly in the hands, 6 in the legs, and 7 in the feet.
- No class is over 7. A part mark is always 1, and always in a record of class 4 of an ordinary mesh: 211 records in face files and 112 in NPC files.
- Every ordinary mesh with an effective occlude byte has textured triangles.
- 38 NPC meshes are cloth. All have the occlude byte 0 and class 0.
- Bytes without an effect are common: `0x01`, `0x11`, `0x21`, `0x31`, and rarely `0x0E`, `0x1E`, `0x2E`, `0x3C`, `0x41`, `0x49`, `0x50`, `0x51`, `0x61`, `0xFE`.

## Kuluu

Kuluu also builds the actor again after a changed look, so its hidden classes follow the new equipment.
Kuluu took the table from an earlier project. It had two errors:

- Class 2 stayed visible under `0x03`.
- Kuluu did not read the part mark, so class 8 parts stayed visible under `0x06` as class 4.

Now Kuluu follows the rule. It hides parts when it builds the actor, so it shows no hair for one frame first. The old table drew too much and never too little:

- 8 NPC models change, all by class 2: 172, 173, 228, 1545, 3013, 3089, 3161 and 3162.
- 161 pairs of a race and an equipment model change some faces: 89 head models, 3 body models (Mithra) and 1 foot model (Tarutaru female).
- 94 of the pairs have `0x03` and 67 have `0x06`. The child rows do not change.

## Unknowns

- A class over 8. The client would test other data behind the nine bytes. No shipped record has one.
