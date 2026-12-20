# Abilities list order and USER/<charid>/aix.dat

Static research for `kuluu-next-f6s0.90` by implement-3471-w7, 2026-12-19.
Reference pin `4cb22de`, game `30261102_0`, generated tree `reference/xi-on-anything/generated` on the Mac mini (November image).
The C was read as evidence only. This file describes behavior and a file layout; it copies no code.

## Rule

The Abilities lists (Job Abil., Weapon Skl., Pet Command, and the other ability categories) read one retained, per-character list of ability ordinals.
The order is history, not a sort key.

1. Each time the list is consulted, the client reconciles it with the current set of known ordinals:
   - when an Abilities list window opens;
   - on each frame while that window is open (a change rebuilds the rows at once);
   - on name and index lookups, for example a typed `/ja` command.
2. Reconcile walks the ordinals in ascending order, in one pass:
   - a listed ordinal that is no longer known is removed; the entries after it close the gap;
   - a known ordinal that is not listed is appended at the end.
   Survivors keep their relative order. Newly known abilities go last, in ascending ordinal order.
3. Each category window shows the entries of its category, in list order. The category byte comes from the ability table (ROM/118/114.DAT `comm` records, see `docs/ability-group-records-20261201.txt`).
4. The Option box Manual move takes one entry out and inserts it at the target index. The new order is kept.
5. The list is saved per character as `USER/<charid hex>/aix.dat` in the game install. It survives logout and client restart.
   A missing or unreadable file, or a stored count of 0x700 or more, starts an empty list.
   The first reconcile on an empty list therefore gives ascending ordinal order.

Ordinal space: job ability id `n` is ordinal `0x200 + n`. Within Job Abil., ascending ordinal is ascending ability id.
The known set for ordinals below 0x700 is the s2c `0x0AC` bitfield: 0xE0 bytes from packet byte 4 are copied whole, so job ability `n` is packet bit `0x200 + n` (packet byte 0x44 onward).
A second ordinal-list source (the Monstrosity update path) clears ordinals 0x700 and up and can set bits up to ordinal 0xAFF.
The list is consulted only when both sources have arrived at least once.
The Magic lists use a separate retained list of 0x400 ordinals with the same reconcile rule. Its window behavior was not checked here.

## aix.dat layout (interoperability contract)

Provenance: the list object constructor and its save registration in the pinned recomp, confirmed by decoding the four 2026-12-19 files under `build/game-installs/30261102_0/USER/`.

| Offset | Size | Field |
| --- | --- | --- |
| 0x0000 | 0x18 | save header: u32 `4`, then 20 bytes not decoded |
| 0x0018 | 0x160 | bitset of listed ordinals (bit `n` = byte `n>>3`, mask `1<<(n&7)`) |
| 0x0178 | 0x1600 | 0xB00 little-endian u16 ordinals, list order; unused entries 0 |
| 0x1778 | 4 | u32 entry count |

File size 6012 bytes.

## Check against recorded lists

The rule predicts the four reference lists recorded on `kuluu-next-f6s0.90` (C, then A, then WAR99/WHM37, then B, one character):

- C, empty file, WHM99: Benediction, Divine Seal, Afflatus Solace, Afflatus Misery, Divine Caress, Sacrosanctity, Asylum.
- A, WAR99/NIN37: every WHM entry is removed; WAR abilities append in id order, Mighty Strikes to Brazen Rush.
- WAR99/WHM37: Divine Seal appends last.
- B, WHM99/WAR49: Mighty Strikes, Retaliation, Restraint, Blood Rage and Brazen Rush are removed.
  Berserk to Provoke and Divine Seal stay. Benediction, Afflatus Solace, Afflatus Misery, Divine Caress, Sacrosanctity and Asylum append.

Shadecheck (charid 7) `USER/7/aix.dat` holds exactly the B job-ability order: 543 to 547, 586, 530, 757, 758, 782, 783, 837.
