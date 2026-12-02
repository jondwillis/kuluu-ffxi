# Conflict and Ballista nameplate colours (research, 2026-12-02)

Actor `survey-e1c4-zw`. Census gap 286, family `nameplate`, owner Bead `kuluu-next-f6s0.27.2`.
Scenario: "Conflict/Ballista team colours in nameplates".
Static research only. No client was launched. No lease was taken.
Related contracts, not repeated here:

- Bead `kuluu-next-f6s0.27.2.2`: the 0x0E6 Conquest/Ballista contract.
- Bead `kuluu-next-f6s0.27.2.4`: the Ballista scoreboard, which also uses colour rows 18 and 19.
- `docs/feature-census-gaps.json` gap 286, `static_triage_2026_12_01` by `survey-e1c4-wp`.
- `docs/trial-staging-recipes-20261201.json`, recipe `allegiance-nameplates`.

## Sources

- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes.
  Image base 0x10000000. Generated C in `generated/all/funcs_*.c` was read as a disassembly listing.
  Jump tables and constant tables were read from `generated/FFXiMain.unpacked.dll`.
  No generated code is copied here. Kuluu must not transcribe it. Addresses apply to this pin only.
- Game: `build/game-installs/30261102_0`.
- Kuluu: tree at `656f8084`.
- Server lead only: Bead text on `scripts/commands/setallegiance.lua` (accepts 0..6). LSB is not a correctness authority.
- Packet offsets below include the 4-byte packet header.

## Findings

### F1. Name colour table

- The menu resource `menu    ncol    ` loads into a 23-entry u32 table at `0x104e2d50`. The loader is `0x1011dd40`.
- Rows used by the selector, by index:

| Row | Use |
| --- | --- |
| 0 | ordinary PC (white) |
| 1 | party member |
| 2 | seeking party |
| 3 | anonymous |
| 4 | NPC, and objects of actor type 3/4/5 |
| 5 | monster |
| 6, 7 | claimed by own party, claimed by another party |
| 8 | yell flag |
| 9 | dead |
| 10..16 | GM levels 3..7, through table `0x1035c5fc` = 10,10,11,12,13,14,15,16 |
| 18..22 | team colours |

- Row 17 has no selector use found in this pass.

### F2. Where the colour is applied

- `0x1008db40` selects the row. It writes the colour into the name draw object (`[actor+0xa0]`, field `+0x78`).
- The per-tick actor update `0x1008e9a0` calls it after flag derivation `0x1008e290`. `0x10096640` calls `0x1008e9a0`.
- The update skips the colour pass when actor state `0x170` is 0x31.
- The selector does nothing when actor field `0x120` bit 9 is clear. The meaning of that bit is open.
- The selector writes nothing for some inputs. The name then keeps the colour from the previous tick.

### F3. Packet inputs

| Opcode | Handler | Field | Actor field | Write site |
| --- | --- | --- | --- | --- |
| s2c 0x00D | `0x10099ae0` (registered at `0x10094431`) | byte 0x29 (Flags3 bits 8..15), allegiance | `0x1ff` | `0x1009a664`, only in the update-mask bit 4 (HP) block |
| s2c 0x00D | same | byte 0x32, BallistaInfo | `0x294` | `0x10099d02`, on every update that is not a despawn |
| s2c 0x037 | `0x1009d0f0` (registered at `0x100944eb`) | u32 at 0x34 shifted right 21, allegiance | `0x1ff` | `0x1009d50f` |
| s2c 0x037 | same | byte 0x39, BallistaInfo | `0x294` | `0x1009d6ac` |
| s2c 0x067, 0x068 | `0x1009cee0` (registered at `0x10094448`, `0x10094454`) | u32 at 0x10 | `0x29c` | when the packet id at 0x04 matches the actor |

- 0x037 applies only to the local player. The handler checks the id at 0x24.
- s2c 0x0E6 (`0x100a21c0`) does not feed the name colour. Its mode 2 stores into local player fields `0x280..0x29c`.
  The census text "0x0E6 BallistaInfo" is a misattribution for the nameplate path.
- Field `0x29c` therefore has two writers: 0x0E6 mode 2 and 0x067/0x068. Its meaning is open. It only changes marker glyphs (F6).
- In LSB body offsets, which exclude the header, 0x00D byte 0x32 is offset 0x2E.

### F4. Derived actor flags used by the selector

`0x1008e290` derives a flag word at actor `0x1d0` each tick. Bits used here:

- bit 0: PC (UniqueNo high byte 0, helper `0x1008e140`). bit 1: NPC.
- bit 4: the actor is in group list selector 0 (party). bit 8: in group list selector 5 (alliance).
  The group lists are walked by `0x100e8cc0` and `0x100e8db0`.
- bit 0x10: monster (`0x120` bit 13). bit 0x100: pet or charmed (`0x12c` bit 13). bit 0x200: self.
- bit 0x400: allegiance in 2..0x63.
- Kuluu's comment that "1D0&4" is a PvP gate is wrong for this pin. Bit 4 is party membership.

Helper predicates:

- `0x1008e8d0(a, b)`: true when both allegiances are 8 or 9 and they differ (opposing belligerents).
- `0x1008e920(a, b)`: true when both are in 0x28..0x2B with opposite parity (enemy team).
- `0x1008e150`: not a PC, not a pet, and allegiance 1.
- `0x1008e180`: finds the master of a pet in the actor table `0x10481ca0..0x104840a0`.
- `0x101cdac0`: returns the local player actor.

### F5. Colour selection order

Each step that picks a row writes it. Later steps overwrite earlier writes unless the text says "stop".

1. `0x120` bit 9 clear: stop, no write.
2. Forced index `0x1d8` below 23: use that row, stop.
   It starts at 0x17 (`0x1008a4b1`). The writer at `0x100bb6e3` is an event or scheduler path, not chased.
3. Actor type `0xee` is 3, 4 or 5: row 4, stop.
4. Dead (state 2 or 3, helper `0x10097a60`): row 9, stop.
5. Team block. It runs when allegiance is in 2..0x63 and not in 0x28..0x2B.
   - When BallistaInfo is non-zero, it picks the row: 1→18, 2→19, 3→20, 4→21, 5→22, 6→21, 7→22. Other values write nothing.
   - Otherwise allegiance picks the row: 2→18, 3→19, 4→20, 5→21, 6→22, 8→0, 9→0. Value 7 writes nothing.
   - Allegiance 0x20..0x27: even→18, odd→19. Other values in the range write nothing.
   - Then, for a PC that is not an opposing belligerent of the local player:
     - not self and in the party list (bit 4): row 1, stop.
     - otherwise keep the team colour (or the previous colour), stop.
   - Non-PCs and opposing-belligerent PCs continue to the steps below.
6. GM level 3..7 from `0x128` bits 11..13: rows 10..16.
7. Claim and pet paths, for monsters or allegiance 8/9 actors. They give rows 6/7 or a blend for another alliance party.
   This step also sets the battle-music byte `0x10481c9c` within the distance constant at `0x1032e6bc`.
8. In the party list: row 1.
9. Yell: row 8. Seeking (`0x140` bit 3, or `0x124` bits 0x200000/0x100000): row 2. Anonymous (`0x124` bit 0x800000): row 3.
10. PC, allegiance-1 NPC (`0x1008e150`), or allegiance 0x28..0x2B: row 0, unless an opposing belligerent.
11. Pet: the master's colour, or row 1 or 4.
12. Monster: row 5. Otherwise row 4.

Consequences:

- A team colour is visible only on PCs. On NPCs and monsters, steps 6..12 always overwrite it.
- For a PC, the team colour beats GM, yell, seeking and anonymous colours.
- A party member with a team allegiance shows the party colour, not the team colour.
- The local player shows its own team colour.
- Allegiance 8/9 PCs that are not hostile show white (row 0), or party colour.
- No linkshell colour rule exists in this selector.

### F6. Name marker glyphs

`0x10097500` picks the primary glyph. `0x10097840` loops slots and only slot 0 computes. It seeds glyph 0x92 (pearl) for a PC with `0x124` bit 27.

Order in `0x10097500`:

1. A non-zero argument: default glyph.
2. PlayOnline: 0x8E. Link dead: 0x8F. Monstrosity (`0x210` non-zero): 0xAB.
3. Team block, same range as F5 step 5. It returns at once.
   - Marker type = BallistaInfo, or allegiance−1 when allegiance ≤ 6, else 0.
   - Type 1→0x9E, 2→0x9F, 3→0xA0, 4→0xA3, 5→0xA4. Type 6: 0xA5 when `0x29c` is non-zero, else 0xA3. Type 7: 0xA5 or 0xA4.
   - Type 0: the seed glyph (pearl or default).
   - Allegiance 0x20..0x27 overrides: even→0xA6, odd→0xA7.
4. Away: 0x90 (or 0xAE/0xAF/0xB0 for NPC ids with high byte 1).
5. GM: table `0x1035c61c` = 93,93,93,95,96,97,98,99 (decimal).
6. Then, in order: `0x1da` set→0x94, 0xAC, 0x9D, 0x91, 0xA8, 0x93, 0xA2/0xB1, 0xA1, bazaar 0x9C, default.

`0x10097730` picks the secondary glyph. In the team range (or when `0x1da` is set) it picks 0xAC, 0x9D, 0x91 or 0xA8. Otherwise none.

`0x100977a0` picks the belligerent 8/9 glyph from tables at `0x1035c624` (Monstrosity family).

Consequence: during a team allegiance the nation glyph replaces away, GM, seeking, mentor, new-player and bazaar glyphs. The seeking state moves to the secondary slot.

### F7. Other consumers of the colour rows

- `0x10220f60` (scoreboard region `0x10220a90`) uses rows 18 and 19. Covered by `kuluu-next-f6s0.27.2.4`.
- `0x1020bd50` (vtable `0x1033ca90` slot 30, created from `0x101d2790`) colours list rows by bits 17..19 of a row word.
  Mapping: 1..7 → 18, 19, 20, 21, 22, 21, 22. This is likely a search or member list. Its identity is open.
- `0x10151260` draws the local player name in fixed row 1 (status or party list self slot).
- `0x100a3800` returns "San d'Oria", "Bastok", "Windurst" for own allegiance 2/3/4, else a dash string. Colour 0x80806060.
  `0x1012e290` and `0x101b95a0` use it, near `menu    targetwi`. It is likely a region or target label. Not chased.
- Other allegiance readers are targeting and hostility checks: `0x10134e40`, `0x101cd7f0`, `0x101cd920`, `0x10083f20`, `0x1009fed0`, `0x10098210`, `0x1012c330`.
- `0x10096c90` (home point menu) skips a timer branch for allegiance 5/6. It is not a nameplate path.
- This pass found no use of the name colour by the target cursor, map dot or party list. That is not proof of absence.

## Kuluu current state (tree `656f8084`)

- Owner: `NameColorPlugin` and `name_color_choice` in `kuluu-render/src/nameplate_color.rs`.
  Callers: `kuluu-render/src/nameplate_billboard.rs`, `kuluu-render/src/minimap/overlay.rs`, `kuluu-render/src/hud/target_panel.rs`.
- Kuluu order: door/transport → NPC, dead, GM rows, then allegiance 2..99 with 2..6 → 18..22, which returns for every entity kind. Then claim, party, PC flags, charm, mob/NPC.
- Kuluu does not read the forced index, BallistaInfo, 0x20..0x27 or 0x28..0x2B.
- Marker owner: `kuluu-render/src/nameplate_marker.rs`. `ballista_nation_marker` (2..6 → 0x9E, 0x9F, 0xA0, 0xA3, 0xA4) ranks last, after bazaar.
- Decode: `ffxi-proto/src/decode/entity.rs` reads Flags3 allegiance. `ffxi-proto/src/decode/status.rs` reads 0x037 allegiance. Neither decodes BallistaInfo.
- Comments in `nameplate_color.rs` cite legacy `research/XIClient`. Those citations are unverified.

## Differences

| Id | Reference | Kuluu | Reason class |
| --- | --- | --- | --- |
| D1 | Team colour beats GM colour for PCs | GM colour first | `needs-fix` |
| D2 | Party member with team allegiance shows row 1 | Keeps team colour | `needs-fix` |
| D3 | Team colour never visible on NPCs or monsters | Applies team colour to all kinds | `needs-fix` |
| D4 | Allegiance 0x20..0x27 → rows 18/19, glyphs 0xA6/0xA7 | No colour; glyph present | `needs-fix` (synthetic route only) |
| D5 | BallistaInfo picks colour and glyph | Not decoded | `needs-fix` (synthetic route only) |
| D6 | Team values with no row keep the previous colour | Falls through to later rules | `undecided` |
| D7 | Non-hostile allegiance 8/9 PC shows white or party at once | Falls through to yell, seeking, anon, GM | `needs-fix` (Monstrosity family) |
| D8 | Nation glyph returns first; glyph 0xA5 exists; seeking moves to secondary | Nation glyph last; no 0xA5 | `needs-fix` |
| D9 | Name colour consumers beyond the nameplate unconfirmed | Minimap and target panel reuse it | `undecided` |
| D10 | `0x1d0` bit 4 is party membership | Comment calls it a PvP gate | `needs-fix` (comment only) |

The staging recipe `allegiance-nameplates` resets with `!setallegiance 0`. Value 0 is the monster allegiance. Reset to 1 instead.

## Paired-trial recipe (xi-trial)

Use leased pair characters only. Spawn no monsters. Do not zone after staging, because allegiance resets on zone.

1. Lease the pair and the reference port:
   `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note <bead>` and `reference-port:<port>`.
   Stop if a lease is held by another actor.
2. Launch the reference in the launcher baseline profile. Verify effective settings. Put both characters in one zone, in view.
3. For each value 2..6: `!setallegiance <value> <remote>`. Capture the remote name from the observer. Then repeat for the observer itself.
4. Party check: form a party. Give both characters allegiance 2. Expect the party colour (D2).
5. Precedence check: set the seeking flag on the remote with allegiance 2. Expect the nation glyph primary and seeking secondary (D8).
   Optional: repeat with a visible GM flag (D1), if the leased account permits it.
6. Run the same steps in Kuluu with `scripts/run-client.py`. Capture the same frames.
7. Restore `!setallegiance 1 <player>` for both characters. Disband the party. Release the leases.

Branches the live server cannot stage (0x20..0x2B, BallistaInfo, NPC allegiance) need synthetic 0x00D injection.
Use the xi-survey lock server: `python3 scripts/synthetic_provider.py lock acquire`. Extend the 0x00D fixtures in `scripts/synthetic-provider/registry.json`.

## Open questions

- Meaning of actor `0x120` bit 9, which gates the whole colour pass.
- What writes the forced index `0x1d8` (`0x100bb6e3`), and when.
- Whether stale colour for unmapped team values is visible in practice (D6).
- Meaning of `0x29c`. Writers are 0x0E6 mode 2 and 0x067/0x068 u32 at 0x10. Glyph 0xA5 depends on it.
- The art of glyph 0xA5.
- Identity of the list widget `0x1020bd50` and the label `0x100a3800`.
- Whether the minimap and target window use the name colour in the reference.
- Whether group list selector 5 is the alliance list.
- How the deployed LSB encodes BallistaInfo and 0x20..0x2B allegiances, if at all.
