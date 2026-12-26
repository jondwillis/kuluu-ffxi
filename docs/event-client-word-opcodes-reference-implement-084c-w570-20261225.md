# Event opcodes that store a client value (0x9C, 0xAF, 0xB1, 0xBE)

Source: static reading of the pinned reference (pin 4cb22de1, game 30261102_0). No live value was read.
Shipped use comes from a walk of the event DATs of zones 0 to 298 with Kuluu's width table.

| Opcode | Stores | Shipped readers found | Kuluu |
|---|---|---|---|
| 0x9C | the client language code, 1 to 4, into +1 | 81 sites compare it | stores the English code, 2 |
| 0xAF | sub 0 the camera eye, sub 1 the look point, whole yalms, into +2 (x), +6 (height), +4 (z) | none with three work destinations | skipped |
| 0xB1 sub 0 | two bits of a client settings word into +2 | 11 sites, zones 50, 104, 109, 119, 231, 236 to 238, 242, 243 | skipped |
| 0xB1 sub 1 | one other bit of that word into +2 | none | skipped |
| 0xB1 sub 2 | 1 into +2 | 32 sites in 17 zones compare it | stores 1 |
| 0xBE | one field of the running request record into +1 | none found | skipped |

A 0xB1 sub above 2 does not advance in the reference. Kuluu steps past it by width.

The reference's settings word is written through an indexed settings setter. Which settings the
0xB1 sub 0 and sub 1 bits hold is not identified.
