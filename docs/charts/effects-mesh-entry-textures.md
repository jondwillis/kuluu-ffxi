# Effect mesh entries and their textures

Read from game 30261102_0. The code was read statically. The mesh counts come from a scan of every DAT of that game.

## Draw of an effect mesh that lists several entries

Scenario: `Effect mesh with several textures: Avenger's Roll cards show their numerals`.

### Question

An effect mesh (DAT chunk `0x1F`) lists materials and untextured entries.
In which order do they draw, which stage table does each take, and what replaces a texture?

### Data layout

Offsets are from the chunk body. All counts are little-endian.

- `+0x00` u16: the low four bits are the layout marker, 3, 5 or 6.
- `+0x04` u8: number of materials. `+0x05` u8: number of untextured entries.
- `+0x06` u16: total of triangles.
- `+0x08`: one u16 triangle count per entry, the materials first.
- Then one 16-byte texture name per material, then the vertices, three for each triangle.
- With marker 5 or 6, the count table is padded to 0, 3, 4, 7, 8, ... counts. With marker 3, the names start at `+0x10` and the vertices at `+0x50`.

### Rule

- The vertices of the entries follow each other in list order.
- The materials draw first, in list order. Each binds its own texture and draws its own count of triangles.
- The untextured entries draw last, as one draw. It takes all triangles after the last material: the total minus the material counts.
  Its size does not come from the counts of the untextured entries. With no untextured entry, triangles left over do not draw.
- All materials share one stage table. The setup flag that ignores texture alpha and blend byte `0x49` select it once for the mesh.
- The untextured draw after materials has one stage: colour `2 * diffuse * factor`, alpha `4 * diffuse * factor`.
  Blend byte `0x44` does not halve that alpha. It does so only in a mesh without any material.
- The texture factor is set once, before the first entry. The alpha promotion of blend byte `0x44` therefore holds for every entry.
- The untextured draw of a specular element switches the later stages off, so it has no environment layer.
- Each name resolves by itself when the mesh loads. A name that resolves to nothing binds no texture for its own entry only.
  That entry keeps the textured table, and the next entry binds its own texture again.
- No generator op replaces a texture. Only the loader, the unloader and the draws reach the name records.
- The UV offset of an element is one texture transform, set before the first entry. It moves every material.
- One element draws all its entries before the next element draws.

### Where it was read

- Entry records: names `f_1003fcf0`, vertices `f_1003fd70`, counts `f_1003fce0`. Load `f_1003fee0`, name lookup `f_10075520`, unload `f_100401c0`.
- Plain element draw `f_10040220`: factor `0x10040275`, mesh without a material `0x10040286`, UV transform `0x100403d1`, material loop `0x10040504`, untextured draw `0x10040557`.
- Texture bind `f_10075960`; the branch for no texture is `0x10075992`.
- Specular element draw `f_100412b0`: material loop `0x100417f9`, untextured draw `0x1004186e`.
- Stage tables: without a material `0x10353348`, its override for blend byte `0x44` `0x103533b4`, untextured after materials `0x10353648`, and the same for the specular element `0x10353c78`.
- The projected element draw `f_10040670` keeps the same order of triangles. It draws them with the picture that the element's own pass made.

### Shipped meshes

- 72254 meshes with marker 3, 5 or 6. 990 of them, in 624 files, list two or more entries.
- 612 list two or more materials and no untextured entry, up to 13 materials. 357 list one material and one untextured entry. 21 list two materials and one untextured entry.
- In every one, the counts add up to the total. No material has a count of 0.
- 14 meshes have no entry at all, such as `s_em/weat/suny/suns` of `ROM/1/26.DAT`. They draw as meshes without a material.
- 1897 generators in 609 files link a mesh with several entries from their own file. Their blend bytes are `0x44`, `0x48` or none. None is a projected element, and 39 specular ones have an untextured entry.
- Every name in these meshes has an image with the same local name in its own file.
- No mesh with several entries is in a weather folder or in DAT 0. So the clouds, the sun, the moon and the target cursor have none.

### Kuluu

- Kuluu keeps the counts of the materials. When counts and total differ, a run stops at the total and the last run takes the rest. No shipped mesh needs this.
- Kuluu draws one mesh per entry for all elements of a generator. So entry 2 of one element draws after entry 1 of the next element.

### Unknowns

- How several overlapping elements of one such mesh look beside the reference. No element order was read from a running client.
- The untextured draw at blend byte `0x49`. It keeps the changed blend factors, but no shipped mesh has it.
