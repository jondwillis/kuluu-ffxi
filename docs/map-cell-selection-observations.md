# Map number and grid cell selection

Bead: kuluu-next-y646. Researched 2026-11-21 by implement-c7a1-y646.

## Identity

- Reference: `reference/xi-on-anything` pin `4cb22de`, November reference root `build/reference-november`.
- Game: `30261102_0`, `FFXiMain.dll` sha256 `d809ebe3...7d48fb`.
- Method: static reading of the recomp's translated code (disassembly comments only), plus a data probe of the November install.
- Live behavior: the recorded survey captures listed under Verification. No new live trial.

## Observable rule

The client does not pick the sub-map by calibrated box. It reads a map number from the collision object under the player.

1. Take the player position (x, y, z). Game y grows downward.
2. Cast a vertical segment from y - 0.51 to y + 9.49 (down) against zone collision.
3. If that misses, cast from y + 0.51 to y - 14.49 (up).
4. If both miss, the map number is 0.
5. On a hit, the map number comes from the hit `CollisionObjectData` record's flags word.
6. Find the zone-map table row whose zone id equals the zone and whose sub byte equals the map number. Equality only; no containment test.
7. The grid label `(%c-%d)` uses that row's divisor and offsets.
8. If no row matches, or the row names no map key item, the label is `(?-?)`.

The clock label, the Map window open path, and the map-availability check all call the same map-number query.
The query has no cache. Each call re-reads the current position, so a floor or corridor change takes effect on the next call.
The availability check falls back to sub 0, then to a zone list, when no exact row exists. The label path has no fallback.
A party-member comparison also compares map numbers. That use is out of scope here.

## Data contract

`CollisionObjectData` (MZB collision object array, `CollisionDataHeader` dword at 0x14, count at 0x18, record stride 0xC0).
The flags word is the dword at record offset 0xA4. Kuluu names it `COLL_OBJECT_FLAGS` in `ffxi-dat/src/mzb.rs`.

    map_number = (((flags >> 26) & 0x3) << 3) | ((flags >> 3) & 0x7)

That gives a 5-bit value, 0 to 31. Bits 3-5 are the low three bits; bits 26-27 are the high two bits.
The map number is per collision object, not per triangle.

Zone-map table: `FFXiMain.dll` file offset 0x596B8 (VA 0x103832B8), stride 0x0E, as `ffxi-dat/src/main_dll.rs` decodes.
The matched field is byte 2 (signed sub id). Byte 3 is the map's 1-based ordinal within the zone.

Provenance: translated original code at VAs 0x101827A0 (map-number query), 0x1016B011 and siblings (flags decode), 0x101F8A40 (row lookup), 0x101F8C10 (label), 0x101F8D40 (availability), 0x101F8E20 (Map window open).

## Verification against data

| Point (x, y, z) | Zone | Hit object | Flags | Map number | Label for that row | Reference |
| --- | --- | --- | --- | --- | --- | --- |
| -127.756, 0, 379.906 | 200 | 46 | 0x00000010 | 2 | G-6 | G-6 (w10 gc1-clock.png) |
| 255, 0, 19 | 200 | 210 | 0x04000030 | 14 | K-8 | K-8 (g4 map2f_65432.png) |
| -306, 0.14, -413 | 4 | 2 | 0x00000010 | 2 | H-7 | H-7 (w4 cl11.png) |

Garlaige sub 3 and sub 14 share calibration, so K-8 alone does not tell them apart. The collision data says 14.

## Open questions

- Which hit the segment query keeps when several surfaces cross it. Assumed nearest along the segment; all three points have one object.
- Whether the query skips collision objects suppressed by an active sub-area (`something2`).
- Which image the reference Map window showed at (255, 19). The data predicts sub 14 (ordinal 4), not sub 3.
- A continuous walk across a map-number boundary is still unobserved live.
