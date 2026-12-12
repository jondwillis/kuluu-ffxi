# Alliance and party markers on the Map and Compass (research, 2026-12-02)

Actor `survey-e1c4-zz42`. Census gap 98, family `map`. Owner Bead `kuluu-next-rvly.5`.
Scenario: "Map: allied-party member position on full Map and minimap".
Static research only. No client was launched. No lease was taken.

## Sources

- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
  Build `2026-11-02`, game `30261102_0`, image base `0x10000000`.
- Method: the generated C in `generated/all/funcs_*.c` was read as a disassembly listing.
  Tables were read from `generated/FFXiMain.unpacked.dll`.
  No generated code is copied here. Kuluu must not transcribe it. Addresses apply to this pin only.
- Kuluu: tree `c8133cf1`.
- Earlier evidence: `docs/alliance-three-client-paired-observations-20261201.json` row `ref-map`.
  The reference Map showed a subject label and two small dots. Own-party and allied dots could not be told apart.
- Earlier evidence: `docs/two-client-party-filter-paired-observations-20261128.json` case `map-same-party`.
  The reference Compass showed a pink own-party dot. It turned blue after the member left.
- `docs/conflict-nameplate-colour-research-20261202.md` gives the actor flag bits used below.

## Findings: the full Map

### F1. The map window owns the dots

- The map window object is the global at `0x10664a40`. Its menu names are `menu    map0`, `mapv2`, `mapv3`, `mapframe`.
- The window keeps 40 marker slots.
  - Sprite entries start at object `+0x174`. Stride is `0x20` bytes.
  - Name and position records start at object `+0x6d8`. Stride is `0x16` bytes.
  - Slots 0..19 are player map markers. The constructor `0x101f9630` sets their kind to 3 (first ten) and 4 (second ten).
  - Slots from 20 up hold party and alliance dots.
- Each dot entry stores a kind byte at entry `+2`, a pixel x at `+6`, a pixel y at `+8`, and a size word `0x10` at `+0xa`.
- The adder is `0x101fa720`. Its arguments are pixel x, pixel y, a name pointer and a same-party flag.
  - Flag set: kind 5. It raises counter `+0x10e`. Search starts at slot 20.
  - Flag clear: kind 6. It raises counter `+0x10f`. Search starts after the own-party slots.
    A helper at `0x10204730` supplies a count. Without it the start is slot 25.
    Using a slot from index 30 up sets byte `+0xa48`.
  - It skips a name that is already in a slot. The two data sources below therefore do not double a dot.
  - It stops at slot 40.
- Own-party dot = kind 5. Allied-party dot = kind 6. The window gives the two a different kind, so the art can differ.
  The sprite art is in the menu resource. Its colour was not read statically.

### F2. Which members get a dot

- The member list is the group list that the client fills from s2c 0x0C8 and 0x0DD.
  - Base object is the global at `0x104e0f48`. Records are `0x70` bytes. Each list holds 20 records.
  - Record `+0x14` is the member id. `+0x18` is the actor index. `+0x2e` is the zone id. `+2` is the name. `+0x34` is the GAttr dword.
  - GAttr bits 0..1 are PartyNo. The local PartyNo sits at `+0x97f8` and in the local record.
- Accessor `0x100e8cc0(selector)` starts a walk. `0x100e8db0` returns the next member.
  - Selector 0: only members whose PartyNo equals the local PartyNo.
  - Selector 5: every record of the same list. It includes all alliance parties.
- The Map uses selector 5. An allied member therefore gets a dot, as an own-party member does.
- The same-party flag is true when the member PartyNo equals the local PartyNo.

### F3. Two data sources, one filter

1. Local actors, `0x101f93c0`. It walks selector 5.
   For each member it takes the actor from the actor table at `0x10481ca0`.
   It needs a loaded draw object at actor `+0xa0`. It reads the actor position.
   It calls the placer `0x101f94d0`.
   `0x101fb060` calls the walker on a map refresh command.
2. Server positions. On open, `0x101fa680` calls `0x100f0800`. That sends a request with client opcode 0x0D2.
   The reply is s2c 0x0A0, handler `0x100f07b0`. It calls the placer `0x101f94d0` for each position.
   The reply carries: member id at 0x04, zone word at 0x08, floats x, y, z at 0x0C, 0x10, 0x14.
   Offsets include the packet header. The request runs once per open (guard byte `+0xa45`).
   This path covers allies who are not loaded as actors.

Filters in the placer `0x101f94d0`, in order:

1. The map object and the position source must exist.
2. Skip the local player (id equals the local id at `[0x104e0f48]+0x3c440`).
3. The zone word must equal the current zone (`+0x3c400`).
4. The member position must resolve to the same map region as the shown map.
   `0x101827a0` casts into zone collision from 10 units above the point and returns a region index.
   `0x101f8a40` finds the map row by zone and region. Rows are 14 bytes at `0x103832b8`.
   A different floor or sub-area gives no dot.
5. The member must be in the alliance list (selector 5). Else no dot.
6. There is no distance limit and no height limit in this function.

Pixel position: `0x101f8b80` scales world x and z by the row scale and adds the row offset. It negates the second axis.
It ignores world y.

### F4. Not on the Map

- No dot code was found for NPCs, monsters, pets, other players or the target.
  The only callers of the region lookup and the dot adder are the map window functions at `0x101f8xxx..0x101fcxxx`.
  This is a negative result from callers of `0x101827a0`, `0x101f8b80` and `0x101f94d0`. It is not proof.
- The marker cycle `0x101fc380` steps through four pages (field `+0x106`).
  Page 2 needs a non-zero `+0x10e` or `+0x10f`. Page 3 needs `+0xa48`. Page meaning is open.

## Findings: the Compass (minimap)

- Not located. Callers of the region lookup are all map window code.
  The Compass menu name `menu    compass` sits in a localised name table at `0x1038b9c8`.
  The code that draws Compass dots was not found in this pass.
- The earlier live row shows a pink own-party dot that turns blue after leaving. That fits a name-colour row.
  The nameplate rows are in `docs/conflict-nameplate-colour-research-20261202.md` F1. Row 1 is party. Row 0 is white.
- Alliance behaviour on the Compass is unknown. Do not copy the Map rule to it.

## Kuluu today

- The Map and the minimap share `sync_marker_layer` in `kuluu-render/src/minimap/overlay.rs`.
  The Map caller is `kuluu-render/src/hud/map_screen.rs`.
- Category `Party` is the set of ids in `snapshot.party`. Alliance rows are not told apart from own-party rows.
- The fill is the nameplate colour. Fallback is pale blue. Dot size is 9 px. Self is 13 px.
- Dots come only from spawned world entities. A member that is not loaded draws nothing.

## Differences

| Id | Reference (static) | Kuluu | Reason class |
| --- | --- | --- | --- |
| M1 | Own-party and allied dots have kind 5 and 6 | One `Party` category, one colour | `undecided` until a probe reads the art |
| M2 | Allies out of actor range get a dot from s2c 0x0A0 after c2s 0x0D2 | No request, no 0x0A0 decode, no dot | `needs-fix` |
| M3 | Dot only when the member position is in the shown map region | Any position inside the image box | `needs-fix` |
| M4 | Dot only when the zone word equals the current zone | Not checked | `needs-fix` |
| M5 | Map shows only party and alliance dots, plus markers | `Vanilla` mask is Self and Party. Other kinds need the radar option | matches the static result |
| M6 | Server positions are one snapshot per open | Per-frame live positions | `undecided`, needs timing trial |
| M7 | Compass alliance rule | Same overlay as the Map | `undecided`, rule not found |

## Live probe

Use `xi.memory.read_*` through the control port `lua` command. Read only. See `reference/xi-on-anything/host/addons/lua_xi.c`.
Check the address translation in that file before the first read.
Verify the baseline profile first.

1. Window: `W = read_uint32(0x10664a40)`. Zero means the Map is closed.
2. For slot `i` in 20..39:
   - Used flag: `read_uint8(W + 0x6d8 + 0x16*i + 0x10)`. Value 1 means used.
   - Name: `read_string(W + 0x6d8 + 0x16*i)`.
   - Kind: `read_uint8(W + 0x174 + 0x20*i + 2)`. Expect 5 for own party and 6 for an allied party.
   - Pixel x, y: `read_int16(W + 0x174 + 0x20*i + 6)` and `+ 8`. Size: `+ 0xa`.
3. Counters: `read_uint8(W + 0x10e)` own-party dots. `read_uint8(W + 0x10f)` allied dots. `read_uint8(W + 0xa48)` overflow flag.
4. Membership truth: record `R = 0x104e0f48 deref + 0x57d8 + 0x70*k` for list 0. Read name `R+2`, id `R+0x14`, GAttr `R+0x34 & 3`.
   Compare the PartyNo with the local value at `[0x104e0f48] + 0x97f8 & 3`.
5. Pair the numbers with a frame crop of each dot at 3x zoom, so colour and shape are visible.
   The kind byte settles which dot is allied even when the pixels are alike.

Record the offsets above as unverified until one run matches the on-screen dots.
Do the same reads with two members of one party and one ally. Then move the ally to another floor, and zone away.

Staging: `docs/alliance-three-client-paired-observations-20261201.json` (SQL partyid and allianceid staging, zone 230).
Place the ally in the same map region, then in another region, then out of actor range.

## Open

- Compass dot code and its alliance rule.
- Sprite art for kinds 5 and 6, and the page meaning at `+0x106`.
- The count helper `0x10204730` that sets the first allied slot.
- Whether the 0x0A0 reply repeats while the Map stays open.

## Compass (follow-up, same day)

Static research only. Same pin, same method. Addresses apply to this pin.

### C1. Where the code is

- The Compass object is the global at `0x1066803c` (size `0x3c`). Constructor `0x102204c0`.
- The per-frame draw is `0x102219c0`. The tick wrapper `0x102203a0` jumps to it.
  It runs only when the object exists and `0x1015f2b0` on `0x106229f0` does not return 1.
- The sprite elements come from the menu resource `menu    compass` (group 3, resource slot 1 at `0x10668044`).
  Accessor `0x10222300(slot, element)`. The draw uses elements 0..5.
  Elements 0 to 4 are the rose ring and the four cardinal labels. Element 5 is the actor dot.
- All actor dots use the same sprite (element 5). Only the tint differs.
- The dots draw only when `0x100ad7c0` is true. That needs the in-game byte `0x104840f3` set.
  It also needs a zone word (`[0x104e0f48]+0x40e2c`, 1-based) that a 228-entry jump table allows.
  The zones that the table rejects were not listed. The clock still draws when it is false.

### C2. Which actors it draws

- It does not use the group list. It scans the actor table `0x10481ca0`, index 0 to `0x8ff`.
- For each actor it skips:
  1. The local actor index (`0x1048712a`).
  2. A null slot.
  3. An actor that fails `0x10098210(actor, 0)`. That test needs actor type byte `+0xee` in {0, 1, 2, 6, 7, 8}.
     It rejects actors with `+0x120` bits `0x4000`, `0x8000` or `0x40000`, and other states.
  4. An actor whose draw object (`+0xa0`) has the hidden bit (`+0xb2` sign) or `+0xb3` bit 0.
  5. An actor whose flag word `+0x1d0` is zero.
- The target is not tested here. The loop has no target branch. There is no target dot in this loop.
- Own and allied members are not split. The party test is `flags & 0xc` (bit 4 party, bit 8 alliance).
  Own party and alliance members get the same tint.
  Bit 8 comes from selector 5, which is the whole alliance. So an ally gets the party tint as an own-party member does.

### C3. Tint rule (first match wins)

The word is passed as `alpha << 24 | tint`. Neutral is `0x808080`, so the sprite looks like a x2 modulate.
The byte order of the tint was not settled statically.

| Order | Test on `+0x1d0` | Tint |
| --- | --- | --- |
| 1 | bit 0 (PC) and word `+0x210` is zero, party or alliance bits (`& 0xc`) set | `0x3060e0` |
| 1 | same, but no party or alliance bit | `0x0040f0` |
| 2 | bit `0x100` (pet or charmed) | `0x30d000` |
| 3 | bit 1 (NPC) | skip if actor state `+0x170` is `0x31`, else `0xb040` |
| 4 | anything else (monsters) | skip unless Compass byte `+0x2f` is set. `0x206060` if `+0x170` is 2 or 3, else `0x808080` |

- The existing live row agrees in kind: party pink, plain PC blue, NPC green, mob red.
  A neutral tint on the sprite shows its own colour, so the sprite is probably red. This is an inference.
- A PC with word `+0x210` non-zero falls through to rows 2 to 4. The field meaning is open.

### C4. Range and fade

- Position: the actor and the local player positions come from the entity at `0x1047e7b0`.
  The offset is rotated by the camera heading and scaled by `[+0x30] * [+0x24] * 0.4`.
  The world z axis is negated (constant `-1.0`).
- Range gate: horizontal distance `D = sqrt(dx^2 + dz^2)`. Draw only when `D <= [+0x34]`.
- Vertical gate: draw only when `|dy| <= 4.0`.
- Horizontal fade: full alpha `[+0x20]` while `D <= [+0x38]`. Then alpha falls linearly to 0 at `[+0x34]`.
- Vertical fade: no fade up to `|dy| = 2.0`. Then alpha falls linearly, `t = (|dy| - 2) * 0.5`, to 0 at 4.0.
- Defaults: constructor sets range 32.0, fade start 16.0, scale 1.0, mob byte 0.
- The setter `0x10220480(range, scale, mobFlag)` sets `+0x34 = range`, `+0x38 = range * 0.5`, `+0x30 = scale`, `+0x2f = mobFlag`.
  Its caller `0x10220570` picks `range = 36.0 * 0.8 = 28.8` and `scale = 0.8`.
  It uses `36.0` and `1.0` instead when one of two zone bytes equals 13 (`[0x104867f0]`, `[0x104867f2]`).
  The mob flag is 1 when `[0x104867f0]` is one of 6, 9, 11, 13, 15, 16.
  It is also 1 when `[0x104867f3]` is non-zero and `[0x104867f2]` is one of that set.
  The caller `0x10220937` runs when `[0x104869d4]` bit 0 is set. The meaning of the four bytes is open.
- So the live range is 28.8 yalms (fade from 14.4) in most areas, and 36 yalms (fade from 18) in areas marked 13.
  Kuluu uses 20.0 yalms with no fade.

### C5. After the actor loop

- The tracked-target block uses `0x100f9610`. It reads the record at `[0x104e0f48]+0x3af48` (type 1 = tracked entity).
  It draws one animated sprite at the offset to the tracked position, clamped by direction to the rose radius.
  It adds the tracked name from `0x1008a8e0`. This matches Kuluu's tracked dot.
  The other type draws a second marker from `0x10220640`. Its meaning is open.
- This is the Widescan/tracking path, not the target. It has nothing to do with allies.

### C6. Does the Compass use the 0x0A0 snapshot?

No. The 0x0A0 callback pointer (`[base+0x1c794]`) is set only by `0x100f0800`. Its only caller is the Map (`0x101fa680`).
The Compass draws only actors that are loaded in the actor table. An ally outside actor range has no Compass dot.

### C7. M6: does 0x0A0 repeat while the Map is open?

- The request `0x101fa680` is guarded by byte `+0xa45`. It sends once, then sets the guard.
- The reset `0x101fa620(arg)` clears the dots and counters. It sets the guard to 1 when `arg` is zero, so no request follows.
  Callers: the walker `0x101f93c0`, two rebuild paths (`0x101f9890`, `0x101f98aa`), and the open path `0x101fbb60`.
- Callers of the request:
  - The page-select handler (`0x101f931c`) when the page word `+0x106` is 2 or more.
  - The next-page and previous-page commands (`0x101fd7ff`, `0x101fd834`).
- So the client asks once per reset, and only when the player pages to the party pages.
  It does not poll.
- The reply handler `0x100f07b0` does not clear the callback. It calls it for every 0x0A0 packet that arrives.
  The server may send one packet per member. Repeat packets are not needed from the client.
- The pages are: page 0 (flag `+0xa46`) and page 1 are user markers.
  Page 2 shows slots 20..29 and needs `+0x10e` or `+0x10f`. Page 3 shows slots 30..39 and needs `+0xa48`.
  So kind 5 and kind 6 dots live on the marker list pages 2 and 3. They draw on the Map picture only while those pages show.
  This page rule is read from the page-step code. The draw gate itself was not read.

### C8. The allied slot-start helper `0x10204730`

- It returns the constant `0x10665548`. That is a cached party table (three parties of up to six members).
  The table is filled by `0x10204190`. Its init is `0x102035c0`.
- Byte `+0x13` of that object is the member count of the first cached party (index 0).
  Bytes `+0x14` and `+0x15` count the other two.
- The adder `0x101fa720` starts a kind 6 dot at slot `0x13 + count`. It falls back to slot 25 when the party window object `[0x10665560]` is zero.
- A kind 5 dot starts at slot 20.
- Whether index 0 is always the local party was not proven.

### C9. Kuluu Compass differences

| Id | Reference (static) | Kuluu | Reason class |
| --- | --- | --- | --- |
| K1 | Range 28.8 yalms (36 in areas marked 13), linear fade from half range | 20 yalms, no fade | `needs-fix` |
| K2 | Vertical gate 4 yalms, fade from 2 | No vertical gate seen | `needs-fix` |
| K3 | One sprite, tinted. Alpha from fade | Coloured round dots, fixed alpha | `undecided` |
| K4 | Party tint for party or alliance members | Party tint for ids in `snapshot.party` | matches if alliance rows are in `snapshot.party` (not checked) |
| K5 | Mobs show only when the zone-byte flag is set | Mobs show when `enemies_visible` | `undecided` |
| K6 | Dots hidden by `0x100ad7c0` zone table | Not checked | `undecided` |
| K7 | Pets and charmed actors use bit `0x100`, order before NPC | Pet kind only | `undecided` |
| K8 | No target dot, no allied split, no 0x0A0 use | Same | matches |

### C10. Probe for the Compass (read only)

- Object: `C = read_uint32(0x1066803c)`. Read `float32` at `C+0x34` (range), `C+0x38` (fade start), `C+0x30` (scale), `C+0x20` (alpha as uint32), and `uint8` at `C+0x2f` (mob flag).
- Zone bytes: `uint8` at `0x104867f0`, `0x104867f2`, `0x104867f3`, and `0x104869d4`.
- Per actor `k`: `A = read_uint32(0x10481ca0 + 4*k)`. Read `uint32` at `A+0x1d0`.
  Check `& 0xc` for the party tint. Compare an own-party member and an ally. Both must show the same bits.
- Pair each read with a crop of the Compass at 3x. Read the tint from the pixel, not from the table.
- Do the three-client staging from the Map section, and move the ally across 14, 20 and 30 yalms.

### Open after the follow-up

- The byte order of the tint. The sprite colour of element 5.
- The zone list that `0x100ad7c0` rejects. The meaning of the four zone bytes and of word `+0x210`.
- Whether Kuluu's `snapshot.party` holds alliance rows in a live alliance.

## Compass monster dots: job gate and latch (2026-12-12)

Actor `implement-c262-w9`, Bead `kuluu-next-rvly.38`. Static research, then a live check on the baseline reference.
Reference pin `4cb22de`, app `build/reference-november`, game `30261102_0`, `FFXiMain.unpacked.dll` sha256 prefix `9ffe724cc88e61a1`.
Read the November listing in `build/reference-november/generated/all/`. The submodule's own `generated/` is the 2026-09-03 build; its addresses differ.
Live: local server slot 0 on `MacBookPro.lan`, Surveyref (charid 9), Northern San d'Oria (231), Synmob (model 2824, level 1) 2 yalms away.
Launch: `scripts/run-reference.py --reference-profile baseline --accept-agreement`. Compass fields were read with `xi.memory` (read only).

### M1. The gate

- The Compass object keeps a monster flag at `+0x2f`, a range at `+0x34`, a fade start at `+0x38`, and a scale at `+0x30`.
- The draw loop gives a dot to an actor of the monster kind only when the flag is set.
  The monster kind is a non-PC actor (server id top byte non-zero) with actor bit `0x2000` at `+0x120`, and no pet bit.
- The job-gate routine `0x10220570` (it calls the setter `0x10220480`) sets the flag when either is true:
  - The main job is THF (6), BST (9), RNG (11), NIN (13), SMN (15) or BLU (16).
  - The support job is in that set and the support job level is not zero.
- The same routine picks range 36.0 and scale 1.0 when the main or the support job is NIN. The support level is not checked for this.
  Otherwise it picks range 28.8 and scale 0.8. The fade start is half the range.
- The job bytes are the main job, main level, support job and support level from s2c 0x061 (offsets 0x0C to 0x0F), stored at `0x104867f0..f3`. The "zone bytes" named earlier in this doc are these job bytes.

### M2. When the gate is evaluated

- The Compass has a show state at `+0xd`: 0 hidden, 1 show requested, 2 fading in, 3 shown, 4 fading out.
- The setter runs only on the step from state 1 to state 2. That step waits for bit 0 of `0x104869d4`, which s2c 0x119 sets.
- So the flag is latched when the Compass appears. A job change while the Compass shows does not change the flag.
- The Compass appears again after a zone-in and after the Map window closes (the Map hides it). Other hide triggers were not listed.

### M3. Live results

| Step | Jobs | Flag | Mob dot |
| --- | --- | --- | --- |
| Fresh login | THF99/WHM49 | 1, range 28.8, scale 0.8 | drawn (`s1_thf_fresh.png`) |
| `!changejob WHM 99` in place | WHM99/WHM49 | 1 (stale) | drawn (`s2_whm_inplace_stale.png`) |
| Re-zone (`!pos 4 0.5 26 231`) | WHM99/WHM49 | 0 | none (`s3_whm_zoned.png`) |
| `!changejob THF 99` in place | THF99/WHM49 | 0 (stale) | none (`s4_thf_inplace_stale.png`) |
| `/map`, then Escape | THF99/WHM49 | 0 while the Map shows, then 1 | drawn (`s6_thf_after_map.png`) |
| Map close | WHM99/WAR49 | 0 | none (`s7_whm_war.png`) |
| Map close | WHM99/THF49 | 1 | drawn (`s8_whm_thf.png`) |
| Map close | WHM99/NIN49 | 1, range 36, scale 1.0 | not captured |
| Map close, each main job with WAR49 | 22 jobs | 1 only for THF, BST, RNG, NIN, SMN, BLU; NIN range 36 | not captured |

- Frames are in `artifacts/implement-c262-w9/` (published). Reads are in `job_sweep_compass_reads.txt` there.
- The alive mob dot is warm red: a pale yellow core near (255, 230, 170) with a red rim near (255, 150, 145), about 4 px across at 1280x720.
- The earlier "no mob dot" trial on `kuluu-next-d9g` changed the job in place after zone-in, so the latched flag stayed 0.

### M4. Not observed live

- Support level 0 with a qualifying support job (expect no flag). The dead tint (`0x206060` when actor state `+0x170` is 2 or 3); a window covered the Compass.
- Which windows other than the Map hide the Compass.
- The rvly.27 range measurement (about 22 yalms) disagrees with the live range field (28.8). The fade may make far dots too faint to detect. Not resolved here.
