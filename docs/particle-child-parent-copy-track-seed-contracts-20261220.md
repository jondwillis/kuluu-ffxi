# Particle child generators, parent copies and creation-time track seeding

Beads: kuluu-next-dwfc.4.5 and kuluu-next-dwfc.4.6 (implement-3471-w31, 2026-12-20).

## Evidence identity

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0` (`build/game-installs/30261102_0`).
- Static read of `reference/xi-on-anything/generated/all/funcs_005.c` instruction comments and the jump tables in `generated/FFXiMain.unpacked.dll`.
  Unpacked DLL sha256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869` (as recorded in `docs/reference-citation-effects-particle-contracts.json`).
- Shipped-data census over every DAT in the game install: 335703 generator chunks (335702 with an op 0x01 record).
  Scripts and raw output: `build/implement-3471-w31/gen_census*.py`, `gen_census.json`, `gen_census2.json`, `ord*.py`, `slot46.py`, `ex96.py`.
- Kuluu read at `218a9c262`, file `kuluu-render-effects/src/particle_sim.rs`.
- No client was launched. Static evidence decides every rule below. The visible effects are left to the paired checks in the linked bugs.

## Terms

- Anchor: the element passed to a generator update. The creation interpreter receives it as its argument.
- Element local position: element +0x54..+0x5C. World position = frame matrix x (position scale x local), when a frame exists (0x10044C40).
- Frame pick (0x100473F0): the element's own frame (+0x108), else the matrix of the generator at +0x100, else the owner generator (+0xFC) matrix at +0xA4.
- Op word: opcode = low byte; next record = record + ((word >> 8) & 0x1F) x 4; slot byte offset = (word >> 11) & 0xFC.

## Child generator lifecycle (sec2 0x44, 0x53, 0x6A; handler 0x1004EE4A)

Creation, at the op's place in the creation list. In shipped data the child op is the last creation op in 11879 of 11882 generators; 3 have a second 0x44 after it.

1. Payload +0 holds a load-resolved generator pointer. The FourCC is at payload +4. A null pointer skips the op.
2. 0x100536C0 clones that generator under the parent generator's resource scope. One clone per element.
3. The clone gets a reference (0x10071E90). Its flags +0x34 lose bits 0..3 and 16. Its emission countdown +0xCC and age +0xC8 are zeroed.
4. The element stores the clone handle at +0x164 and in its op slot. The clone stores the element at +0xF8.
5. 0x53 and 0x6A only: the clone's matrix becomes the rotation of the element's Euler angles (+0xE0..+0xE8).
   - It is multiplied by the rotation part of the parent's frame, if one exists.
   - 0x6A then multiplies in the rotation part of a global camera matrix (0x1047D158 + 0xC10).
   - Translation = the element's world position. Clone position scale +0x78 = element scale +0xEC..+0xF4.
   - Clone size scale +0x84 = the parent's size scale (its frame +0x50, else its generator +0x84).
6. The clone runs one generator update (0x100496F0) at once, with the element as anchor. This is the first child emission, in the parent's birth frame.

Per frame, from the parent element's sec3 list. In shipped data the updater is always the last sec3 op, so it runs after the parent aged and moved in that frame.

- sec3 0x25 (0x1004B5D0, paired with 0x44 in 9837 of 9840 generators): one child update with the element as anchor, only while the element's remaining life +0x110 is not 0.
- sec3 0x33 and 0x46 (0x1004B604, paired with 0x53 and 0x6A): first refresh the clone transform as in step 5.
  - Position scale = parent generator position scale x element scale. 0x46 multiplies in the camera rotation (0x10015240); 0x33 the parent frame rotation.
  - Then one child update, while remaining life is not 0, or while the clone's duration +0xD0 is not 0.
- Element life: remaining = max = life + random variance (op 0x01, record +0x22/+0x24). Life 0 means endless: ageing skips it and remaining stays 0.
  So a child of an endless parent gets no sec3 0x25 updates. Shipped: no 0x44 parent has life 0; 68 0x53 parents do.

Emission with an anchor (0x1004A595..0x1004A7A8 into 0x1004E8D0):

- Each emitted element runs the clone's creation list with the anchor. At the end it copies the anchor's view-space position +0x188, depth key +0x12C and +0x138. These are recomputed at the element's next view update.

Parent death (element tick 0x10044AE0, destructor 0x100449DF):

- An element dies when its remaining life falls below 1.0 after ageing. ElemDie (sec4) runs first.
- Death releases the clone reference, clears the clone's +0xF8 and the element's +0x164. The clone is freed only when its count reaches 0.
- Each live element of the clone holds a reference (0x10048100). So the clone's elements live on to their own end. Nothing updates the clone again, so it emits no more.
- Exception: op 0x01 flag bit 29 (103 shipped generators, for example ROM/338/71.DAT `iro_/nul0`). The element stays at remaining life 0 while its clone count is above 1.
- Elements tick independently (0x10044AE0 then the sec3 interpreter 0x1004A980). A child element does not depend on its parent element after creation.

## Parent-copy ops (all need an anchor; with no anchor each op does nothing)

| Op | Handler | Payload | Rule | Shipped |
| --- | --- | --- | --- | --- |
| 0x45 | 0x1004F8E5 | none | See below. Adds the anchor's local position. | 39920 generators |
| 0x86 | 0x1004FAC3 | none | As 0x45, but with op 0x01 bit 23 it copies only the anchor frame translation and the scales through the element frame. | 6 |
| 0x46 | 0x1004FC85 | f32 multiplier | Copies the anchor's first sec3 0x02 velocity slot (3 floats, lookup 0x10049330) into its own slot x multiplier; slot word 3 = 1.0. | 499 |
| 0x47 | 0x1004FD62 | none | Element rotation +0xE0..+0xE8 = anchor rotation. | 2581 |
| 0x79 | 0x1004FDC3 | none | Element rotation += anchor rotation. | 135 |
| 0x48 | 0x1004FE57 | none | Element colour dword +0xF8 (RGBA, set by sec2 0x16) = anchor colour dword. | 1973 |
| 0x49 | 0x1004FD94 | none | Element scale +0xEC..+0xF4 (x, y, z) = anchor scale. | 780 |
| 0x7A | 0x1004FE0D | none | Element scale += anchor scale. | 2 |
| 0x98 | 0x1004F126 | none | If the anchor's remaining life is not 0: copy its remaining and max life. Copy word 0 and word 3 of its sec2 0x3E oscillation slot. | 6 (12 child joins, ROM4/0/21.DAT `d_ri/effe/lake/ppp1`) |
| 0x99, 0x9A | 0x1004F1AE, 0x1004F238 | none | As 0x98 for the 0x3F (word 1) and 0x40 (word 2) slots. | 0 |

0x45 in detail:

1. The generator adopts the anchor generator's actor links and attach selector bits (resource node +0x30; 0x1003C740, 0x1003B7B0, 0x1003B830).
2. With op 0x01 flag bit 23 (the element owns a frame copy at +0x108): the anchor's frame matrix is copied into it.
   The anchor generator's position scale (+0x78) and size scale (+0x84) are copied into this generator. Both elements need a frame.
3. Without bit 23: if the element has no frame and the anchor has one, the element borrows the anchor's generator (element +0x100). It then follows that generator's live frame.
4. Always: element local position += anchor local position. The creation interpreter's spawn-position copy is refreshed.

Consequence: a 0x44 child element starts at the parent's position plus its own base and spread, in the parent's frame. It does not follow the parent element afterwards.
0x46 runs after sec2 0x02 in every shipped case, so it replaces the authored initial velocity. Later sec2 0x08, 0x41 and 0x03 still add to it.

Child joins in shipped data (child resolved in the same DAT):

- 0x44: 9838 children; 9643 carry 0x45, 7713 set op 0x01 bit 23, 2220 have a nonzero op 0x01 base position, 195 have no 0x45 or 0x86.
- 0x53: 1817 children; 246 carry 0x45, 1571 have neither (they ride the clone transform).
- 0x6A: 227 children; 70 carry 0x45, 157 have neither.
- sec4 0x01: 6690 children; 6199 carry 0x45; 0x47 561, 0x48 537, 0x49 355, 0x46 64.

## Section 4 (ElemDie 0x1004E720, table 0x1004E8B4, index opcode - 1, 6 entries)

- 0x01 (0x1004E7E6): uses the load-resolved generator in payload +0, not a per-element clone. If the generator is running, it is restarted (0x100538E0).
  It sets the countdown +0xD6 to trunc(step + 1), clears +0xCC, runs one update with the dying element as anchor, stops the generator (0x10053890) and restores the countdown.
  So each death emits one burst. The dying element is the anchor, so the child's 0x45..0x49 ops copy from it.
- 0x05 (0x1004E799): remaining life = max life (relife). Recorded earlier in `docs/reference-citation-effects-particle2-contracts.json`.

## Creation-time track seeding (Bead kuluu-next-dwfc.4.6)

Common rule: a creation track op stores payload +0 (load-resolved track pointer) in slot word 0 and payload +8 (flags) in slot word 1.
Slot word 2 is the seed. The paired sec3 applier uses the slot named by its own op word.
Progress for every life track = 1 - remaining / max life, set by sec3 0x0E (0x1004D6BD), the first sec3 op. It is 0 for endless elements.

| Creation op | Handler | Seed (slot word 2) | Applier | Applier rule |
| --- | --- | --- | --- | --- |
| 0x21, 0x22, 0x23 | 0x100504C1, 0x10050707, 0x10050740 | element position x, y, z when the op runs | sec3 0x0F, 0x10, 0x11 (0x1004B975, 0x1004B9E8, 0x1004BA40) | position = seed + sample(progress) with key 0 forced to 0; curve by flags & 0xF |
| 0x95, 0x96, 0x97 | same handlers | same | sec3 0x6B, 0x6C, 0x6D (0x1004B816, 0x1004B8B2, 0x1004B90A) | position = seed + sample(Vana'diel day fraction at 0x1065DCCC), key 0 forced to 0 |
| 0x27, 0x28, 0x29 | 0x100505AC, 0x100505E7, 0x10050623 (tail 0x1005088E) | element scale x, y, z when the op runs | sec3 0x15, 0x16, 0x17 (0x1004BB10, 0x1004BB83, 0x1004BBF6) | scale = sample(progress) with key 0 replaced by the seed |
| 0x69 | 0x10050B27 | pointer to this generator's sec3 0x2C record | sec3 0x44 (0x1004BFDF) | if the track resource is valid (0x10072FB0), the sample (no key override) is written into the 0x2C record's payload word 0 |

- Order: in shipped data no position writer follows 0x21..0x23, except 20 records followed by sec2 0x54 (ROM3/0/0.DAT `s_ju/weat/clod/tobi/dw01`).
  No scale writer (0x0F, 0x10, 0x11, 0x49, 0x7A) follows 0x27..0x29. So each seed equals the final spawn value.
- 0x69 writes into the generator definition, shared by all its elements. All 14 shipped 0x69 generators put sec3 0x44 directly before 0x2C.
  So each element's 0x2C uses its own sample. 0x2C then scales the velocity slot by pow(factor, frames).
- With no track pointer, the position applier keeps the channel at the seed. No shipped case is known.
- Examples: position track ROM9/0/9.DAT `f_en/effe/sea0/4bl1` (x, eased; see `docs/particle-position-track-spec-20261206.md`).
  0x69: ROM9/0/10.DAT `f_yo/door/rot1/cll1` (dampen 0.9909, 14 elements) and ROM/0/0.DAT `syst/effe/ner3/gn30`.
  Day-fraction track: ROM9/0/19.DAT `d_su/effe/sow1/aw22` (0x96 with sec3 0x6C; 401 of 418 such records are y).
- UV scroll (sec3 0x27/0x28) is per element from its spawn. It is already paired live: `docs/uv-scroll-paired-live-survey-131d-w495-20261209.json`.

## Kuluu comparison (218a9c262, kuluu-render-effects/src/particle_sim.rs)

| Contract | Kuluu | Class |
| --- | --- | --- |
| Child clone per element at birth; parent link | `instantiate_child_generators`, `Particle.child_gens`, `LiveGenerator.parent` | matches |
| First child update in the parent's birth frame | queued in `emit`, spawned after the frame | needs-fix, kuluu-next-dwfc.4.23 |
| Per-frame child update after the parent's update | `anchor_children` reads the anchor before `advance_simulator` | needs-fix, kuluu-next-dwfc.4.23 |
| 0x44 + 0x45: add the anchor local position, keep own base and spread, no follow | `emit` replaces the position; `anchor_children` moves the origin with the parent each frame | needs-fix, kuluu-next-dwfc.4.23 |
| 0x44 child without 0x45 (195) | placed on the parent | undecided: the clone's own frame is not traced |
| 0x53/0x6A clone transform: parent rotation, scale, size scale, camera rotation | translation only; sec3 0x25/0x33/0x46 flags unread | needs-fix, kuluu-next-dwfc.4.24 |
| sec4 0x01: dying element is the anchor | `reap_expired_within` queues the burst with `anchor: None` | needs-fix, kuluu-next-dwfc.4.25 |
| 0x46 replaces the velocity with the raw anchor slot | adds the rotated world velocity plus `rel_vel` | needs-fix, kuluu-next-dwfc.4.26 |
| 0x47 copy rotation | `emit` copies `rotation` | matches |
| 0x79 add rotation, 0x7A add scale, 0x98 life and oscillation copy | not applied or not parsed | needs-fix, kuluu-next-dwfc.4.26 |
| 0x49 copies x, y and z scale | copies `scale` (x, y) only | needs-fix, kuluu-next-dwfc.4.26 |
| 0x48 copies the RGBA dword | copied spawn `rgb` only; the life tracks write +0xF8 (`docs/parent-colour-copy-static-read-implement-2d89-w35-20261228.json`) | needs-fix, kuluu-next-fk50.242 |
| Parent death leaves the child's elements alive; no further emission | `remove_dead_generators` despawns the child generator and its particles | needs-fix, kuluu-next-dwfc.4.27 |
| Op 0x01 bit 29 linger; endless parent gets no 0x25 updates | not modelled; endless parent gets an endless window | needs-fix, kuluu-next-dwfc.4.27 |
| sec4 0x01 one burst per death | expiry spawn, window 0 | matches |
| Position track seed and key 0 = 0 | `track_local` with `spawn_pos` | matches |
| Scale track seed | `particle_draw` `sample_from(progress, Some(scale_seed))` | matches |
| 0x69 + sec3 0x44 dampening factor | `GeneratorTracks.dampening_factor` sampled per element in `advance_generator` | matches for all shipped data |
| UV scroll per element | `advance_generator` `p.uv` | matches (paired live) |
| sec2 0x95..0x97 + sec3 0x6B..0x6D day-fraction position tracks | not parsed | needs-fix, kuluu-next-dwfc.4.28 |
