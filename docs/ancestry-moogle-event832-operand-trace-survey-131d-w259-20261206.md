# Ancestry Moogle event 832: operand trace for the preview model swap, ghost modes and camera

Actor: survey-131d-w259, 2026-12-06. Evidence for `kuluu-next-f6s0.32.7.3`. Static only. No client, server, lease or lock was used.
This document describes observable event-script behaviour in our own words. It copies no recompiled or decompiled code. Addresses are provenance only.

## Method and provenance

- Reference pin `4cb22de1`, game `30261102_0`, event DATs of the install `build/game-installs/30261102_0`: `ROM/21/41.DAT` (zone 232 Port San d'Oria), `ROM/21/45.DAT` (zone 236 Port Bastok), `ROM/21/48.DAT` (zone 239 Windurst Walls).
  Bytecode is an interoperability format. The container layout is the one `scripts/event_dat_blocks.py` reads.
- Walk: a recursive walk from every event entry of the three actor blocks per zone, with the Kuluu width table (`ffxi-event` `sub_size`, fixed by `kuluu-next-f6s0.32.7.2`). The walk reached every path with no desync. A scratch test printed each decoded instruction with its raw bytes. The scratch test was deleted; nothing was added to the repository.
- The work-operand rule is the VM's own: a u16 below 80 is local work `Ln`; `0x1000 + n` is zone work `Zn`; `0x1700 + n - 8` is message parameter `MPn`; a value with bit `0x8000` set is the block's immediate table entry `Rn` (n = low 15 bits). Entity operands are 32-bit server ids; `0x7ffffff0` is the local player and `0x7ffffff8` is the screen overlay alias.
- Earlier static work: `docs/ancestry-moogle-research-20261202.md` sections 2 to 4, 10, 13. This trace adds the per-operand field mapping that the Bead asked for and checks it against all three zones.
- Dynamic trace not done. The Bead asked for a reference control-port trace; the static decode answers every question below, and the field values already match the reference frames of `docs/ancestry-moogle-paired-observations-20261202.json`. A live check is listed in the last section.

## Entry copy: where the trigger parameters go (event 832, entry `0x004C`)

| Instruction | Meaning |
| --- | --- |
| `L0 = Z2`, `L1 = Z3`, `L3 = Z4`, `L2 = Z5`, `L11 = Z7` | Event parameters: race (1 to 8), face (0 to 7), size (0 to 2), hair (0 or 1), flags |
| `L4 = L0`, `L5 = L1`, `L6 = L2`, `L7 = L3` | Working race, face, hair, size. The menu edits `L4` to `L7` |
| `Z80 = L0`, `Z81 = L1`, `Z82 = L2`, `Z83 = L3` | Original-look copy for the ghost actor and the exit restore (zone 236: `Z65..Z68`; zone 239: `Z33..Z36`, per research section 1) |
| `0x43 00`, `0x43 01` with `Z1` bits 0 to 7 = 2 | Option-2 update: asks the server for the player's equipment words. After the ack, `L12..L19 = Z2..Z9` (head, body, hands, legs, feet, main, sub, ranged) |

## Opcode 0xB6 sub 0x16 (22 bytes): player look override

Form: `B6 16 <race> <face word> <head> <body> <hands> <legs> <feet> <main> <sub> <ranged>`; ten work operands. It targets the local player. After it, `0x80` on the player waits for the model reload.
The face word is `face * 2 + hair`. A face of 0 to 7 and a hair of 0 or 1 give 0 to 15.
Three sites per zone. Offsets are zone 232; zones 236 and 239 differ by at most 6 bytes (listed below).

| Site (232) | Where it runs | Race | Face word | Armour words (head, body, hands, legs, feet) | Weapon words (main, sub, ranged) |
| --- | --- | --- | --- | --- | --- |
| `0x0C60` | Preview, subroutine `0x0C51`. Runs at scene start and after each race, face or hair pick. First `L8 = L5`, then `L8 = L8 * 2`, then `L8 = L8 + L6` | `L4` (working race) | `L8` | `R44` = 8 five times | `R1` = 0 three times |
| `0x0CBA` | Exit restore, subroutine `0x0CA4`, when flag bit 1 of `L11` is set. `L8 = L1 * 2 + L2` first | `L0` (original race) | `L8` | head `R75` = 4096, then `L13..L16` | `L17..L19` |
| `0x0CD3` | Same subroutine, flag bit 1 clear | `L0` | `L8` | `L12..L16` | `L17..L19` |

The reply words `L12..L19` are head, body, hands, legs, feet, main, sub, ranged, from the option-2 update.

So:

- Race: operand 1 of `B6 16`, from `L4`. Race values 1 to 8 are Hume M, Hume F, Elvaan M, Elvaan F, Tarutaru M, Tarutaru F, Mithra, Galka. The same row also picks the idle animation key and the race song (see below).
- Face and hair: operand 2 of `B6 16`, as `face * 2 + hair`. Race submenu rows write `L4`; face submenu rows 0 to 7 write `L5` = 0 to 7; hair rows write `L6` = 0 or 1. Each of those then calls `0x0C51`.
- Preview look is always: new race, new face word, five armour words 8, three weapon words 0. The preview never carries the player's real gear.
- Restore look is: original race and face word, the real equipment words from the option-2 reply, head replaced by 4096 when flag bit 1 is set.

## Opcode 0xB6 sub 0x17 (4 bytes) with 0x9D sub 0: player scale

Form: `B6 17 <percent>`. The player model scale is `percent / 100`.
The percent comes from `0x9D 00 <table u16> <dst work> <index work>`, which reads table entry `index` into `dst`. Here the table is at `0x0D2C` (zone 236: `0x0D32`), `dst` = `L10`, `index` = `L9`. `L9` is built as `(race - 1) * 4 + size`: copy the race, subtract 1, multiply by the immediate `R29` = 4, add the size.

| Site (232) | Race used | Size used | Meaning |
| --- | --- | --- | --- |
| `0x0D08` (after `0x0CEE`) | `L0` | `L3` | Restore the original scale at exit |
| `0x0D27` (after `0x0D0D`) | `L4` | `L7` | Preview scale after a race or size pick |

Size rows 0 to 2 write `L7` = 0 to 2 and call `0x0D0D` only (no look change). Percent values (research section 4): Hume and Elvaan 95, 100, 105; Tarutaru 82, 87, 92; Mithra 89, 93, 97; Galka 92, 96, 100.

## Opcode 0x9D sub 7 (6 bytes): idle animation variant only

Form: `9D 07 <table u16> <index work>`. It calls the code offset found at `table + 2 * index`, pushing the return address on the VM's jump stack.
Two sites, both with `index` = `L27`, where `L27 = (race - 1) * 4 + size` built from `L4` and `L7`:

| Site (232) | Table | Role |
| --- | --- | --- |
| `0x0E82` (inside idle-start subroutine `0x0D6C`) | `0x101A` | Start the idle animation variant with the scheduler opcode `0x45`. Callees begin at `0x10BA` and use keys such as `c06i`, `shm1`, `shm2`, `shm3` |
| `0x0F7E` (inside idle-stop subroutine `0x0E8C`) | `0x106A` | Stop the same variant with `0x55` |

Both run only when the free camera is on (`L25` is nonzero). With the camera off, subroutines `0x0D6C` and `0x0E8C` branch on the race (`L4`) to fixed keys `shm0`, `shf0`, `sem0`, `sef0`, `stm0`, `stm0`, `smf0`, `sgm0` instead.
Result: `0x9D 07` carries no race, face, size, ghost or camera value to render. It only selects an animation key. Kuluu needs the call mechanism (done in `ce613b75`) and may treat the animation keys as cosmetic.

## Ghost ("Previous Race") actor

The ghost is actor `+2` of the zone block (17727689 in zone 232; 17744241 in 236; 17756515 in 239). Its tag-2 routine runs once when the Moogle requests it (`0x29`) and sets its own look:

| Instruction | Meaning |
| --- | --- |
| `L0 = Z81`, `L0 = L0 * 2` (immediate 2), `L0 = L0 + Z82` | Face word from the original-look copy |
| `B6 0B <race = Z80> <face word = L0> <head..feet = R1 five times (8)> <main, sub = R2 twice (0)>` (20 bytes) | NPC look set on the actor itself. Race, then face word, five armour words 8, two weapon words 0 |
| `L1 = Z80`, `L1 = L1 - 1`, `L1 = L1 * 4`, `L1 = L1 + Z83`, `9D 00 <table 0x0048> <dst L2> <index L1>` | Same size index rule, table local to this block |
| `B6 0F <L2>` (4 bytes) | NPC scale percent on the actor itself |

So the ghost never changes during the menu: it always shows the original race, face, hair and size. Only its display state and position change.

## Ghost display modes (menu row 5, message 12241): not in 0xB6 or 0x9D

The three zone-wide selector variables live in the Moogle block. The effect opcodes are `0x6C` (transparency), `0x4E` (show or hide) and `0xBA` (place).

| Row | Variable written | Effect opcodes (entity = ghost unless noted) |
| --- | --- | --- |
| 0 Display edits | `L24 = 0` (`R1`) | `0x6C` on the player (`0x7ffffff0`), value `R57` = 128, over `R17` = 30 frames (normal) |
| 1 Display translucently | `L24 = 1` (`R19`) | `0x6C` on the player, value `R58` = 48, 30 frames |
| 2 Don't display old | `L23 = 2` (`R6`) | `0x4E 01` on the ghost (hide). This is the state at scene start |
| 3 Display old | `L23 = 0` (`R1`) | `0x4E 00` (show), `0x6C` on the ghost value 128 |
| 4 Display old translucently | `L23 = 1` (`R19`) | `0x4E 00`, `0x6C` on the ghost value 48 |
| 5 Display overlap | `L22 = 1` | `0xBA` on the ghost to (0, 0, 0), heading 0 |
| 6 Display old to the side | `L22 = 0` | `0xBA` on the ghost to x `R1` = 0, y `L21` = 1500, z 0, heading `L20` = 192 (`L21 = R20`, `L20 = R21` set at scene start) |
| 7 Back | none | Return to the menu |

The `0xBA` operands are `<entity u32> <x> <y> <z> <heading>` as work operands. The side position `(0, 1500, 0)` with heading 192 is also applied at scene setup (offset `0x015B`).
The "(race before change)" and "Selected" markers use `MP10..MP13` (`MP10` race, `MP11` face + 1, `MP12` hair, `MP13` size) copied from `L4..L7` or `L0..L3`.

## Camera (menu row 4, message 12234): `0x46` only

- Scene start: `0x46 01` (lock) at offset `0x0113`.
- Row 4 on: message 12234 (hint), `0x46 00` (release), then `0x46 03 <x> <y> <z>`: three work operands `R31` = 4000, `R32` = 4294966096 (read as a signed 32-bit value, -1200), `R1` = 0. The VM scales each by 0.001, so the offset from the player is (4.0, -1.2, 0). Then `L25 = R11` = -1 (the camera flag). Repeats at `0x034B` (zones 232 and 239) and `0x0351` (zone 236).
- Row 4 off: `0x46 01` re-locks and `L25 = R1` = 0, then idle-start and idle-stop subroutines run once.
- Exit: `0x46 00` at offset `0x01AE` and again at `0x01F7`.
- The face submenu close-up seen in the reference (`docs/ancestry-moogle-survey-131d-w140-20261205.json`) is not driven by a `0x46 03` operand in the 832 script. No other `0x46` form appears on the menu path, so the close-up is a separate effect of the face submenu window (client UI side), not the event camera offset. Confirm with the live check below.

## Zone differences

| Item | 232 | 236 | 239 |
| --- | --- | --- | --- |
| `B6 16` sites | `0C60`, `0CBA`, `0CD3` | `0C66`, `0CC0`, `0CD9` | same as 232 |
| `B6 17` sites | `0D08`, `0D27` | `0D0E`, `0D2D` | same as 232 |
| `9D 00` table | `0x0D2C` | `0x0D32` | `0x0D2C` |
| `9D 07` tables | `0x101A`, `0x106A` | `0x1020`, `0x1070` | same as 232 |
| `46 03` | `0x034B` | `0x0351` | `0x034B` |

Operand shape is identical. Only message ids, the music slots and the scratch zone-work base differ (research section 1).

## What Kuluu has to produce, per menu row (observable contract)

| Row | Observable | Source field |
| --- | --- | --- |
| Race pick | Local player model changes race, scale follows the size table, idle key changes, race song plays | `B6 16` operand 1 = `L4`; `B6 17` from table index `(L4-1)*4 + L7` |
| Face pick | Head swaps (face word `face*2+hair`); camera moves close to the head in the reference | `B6 16` operand 2 = `L5*2+L6` |
| Hair pick | Hair colour swaps | same operand with `L6` |
| Size pick | Model scale changes (no look change) | `B6 17` from `(L4-1)*4 + L7` |
| Display settings | Translucency of the player (edits) and of the ghost (old), ghost hidden, overlapped or at the side | `0x6C` values 128 or 48, `0x4E`, `0xBA` as above |
| Camera toggle | Free camera at offset (4.0, -1.2, 0) from the player, or the locked camera | `0x46 03` operands 4000, -1200, 0 (x 0.001) |
| Exit | Original look and scale restored, camera and clock released, zone map back (`0x35`) | `B6 16` with `L0` and the option-2 words; `B6 17` with `L0`, `L3` |

## Not decoded here

1. Whether the reference applies `0x6C` to the whole player including worn gear (the preview sets armour words 8, so there is little gear to be translucent). Take a frame pair on the Display translucently row.
2. The face-submenu close-up camera (see above). One reference frame pair with the `0x46` state read back (`FFXI_MOTIONLOG` camera eye and target) would settle it.
3. The key lists of the `0x9D 07` callees beyond the first four.

Live check (needs a pair and a local server; run in `kuluu-next-j5tt` leg L5): reference `FFXI_MOTIONLOG` camera log across rows 1 and 4, frames per race, face, size and display row. Compare with this table.
