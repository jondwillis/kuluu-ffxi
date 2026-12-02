# Title changer NPCs: static event research

## Provenance

- Bead: `kuluu-next-yxn4.29` (owned by another session; this record is linked from a comment only).
- Census gap 304: "NPC title selection: nearby announcement and daily random selection".
- Actor: `survey-e1c4-yw`. Date: 2026-12-02. Host: Mac mini. Method: static reading only. No client launch, no server use.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (image base `0x10000000`). Recomp read: `generated/all/funcs_012.c` (event VM) and the s2c handlers listed below.
- DATs read from `build/game-installs/30261102_0`. File ids resolve through the install's `VTABLE.DAT`/`FTABLE.DAT`.
  Event DAT id = zone + 5820 below zone 256, zone + 84735 from 256. Dialog DAT id = zone + 6420 below 256, zone + 85335 from 256.
  NPC names come from the NPC list DAT (6720 + zone; 86491 for zone 256).
- Server scripts read from the deployed lock-server image: `/Users/jon/OrbStack/docker/containers/xi-survey-map-1/server/scripts/`
  (`globals/title_changer.lua` and the twelve zone NPC scripts that call it).
- Kuluu files read at commit `3700db06`: `ffxi-event/src/vm.rs`, `ffxi-event/src/opcode_meta.rs`, `ffxi-event/src/vm/completion.rs`,
  `ffxi-dat/src/dmsg.rs`, `ffxi-dat/src/event_locate.rs`, `kuluu-session/src/event_dialog.rs`, `kuluu-session/src/session/mod.rs`,
  `scripts/synthetic-provider/registry.json`.
- Earlier records reused: `docs/npc-title-selection-observations-20261122.json`, `docs/title-changer-retrial-20261130.json`,
  Bead `kuluu-next-ce2h` (0x027 announcement fixtures) and the `kuluu-next-yxn4.29` comments.
- Addresses are provenance only. The rules below are our own description. No recomp code is copied.
- Event bytecode, operand encoding and dialog strings are interoperability contracts and are given exactly.

| File id | Role | Path | SHA-256 |
| --- | --- | --- | --- |
| 5846 | Event DAT, zone 26 Tavnazian Safehold | `ROM3/0/92.DAT` | `7502e454d46e197bd2ed01a337d44e8db3fd383987dc0c7550da9c39e4af7ac1` |
| 6446 | Dialog DAT, zone 26 Tavnazian Safehold | `ROM3/2/36.DAT` | `6cb918c10786dbaacdc1ce40d2f84637d09849eabc86fdd28334debf7c5b59ef` |
| 5870 | Event DAT, zone 50 Aht Urhgan Whitegate | `ROM4/0/55.DAT` | `108aa8cb72734c272897436a103ebd3bfeabbef85b2b935c658aed6acd1475ba` |
| 6470 | Dialog DAT, zone 50 Aht Urhgan Whitegate | `ROM4/0/123.DAT` | `5648d64dda800d61c2d6e52bb60a04c5a95029e4fa4a1a5c15377d840795d1c8` |
| 5900 | Event DAT, zone 80 Southern San d'Oria [S] | `ROM/20/17.DAT` | `6425d14bb57a5075657148485dac4a17f04d82c25204da77890160249f6b3ec2` |
| 6500 | Dialog DAT, zone 80 Southern San d'Oria [S] | `ROM/24/17.DAT` | `c639f86a51e7e582b516d8af72b2ed155bb9aaca01ef694a9d4e50512a12a5d1` |
| 5907 | Event DAT, zone 87 Bastok Markets [S] | `ROM/20/24.DAT` | `0c9b2876465365549f3056162344010edb8926c7de367ca3edf413f808a7c3d5` |
| 6507 | Dialog DAT, zone 87 Bastok Markets [S] | `ROM/24/24.DAT` | `af46792092e8015a5bf778b920bfaab7838ef259313c127699a6ca13dfeef1a7` |
| 5914 | Event DAT, zone 94 Windurst Waters [S] | `ROM/20/31.DAT` | `53b24d81a5f1870008777d6c0012648c7e0981695abbff4864a65decb673468a` |
| 6514 | Dialog DAT, zone 94 Windurst Waters [S] | `ROM/24/31.DAT` | `26608c80c407997225cf68acfd5cae6d14c290ea0735c3309086fb1a3f2349f1` |
| 6050 | Event DAT, zone 230 Southern San d'Oria | `ROM/21/39.DAT` | `9af8ffee2523e77e3bb857303fa6e39df2a573081d7a619a30c5599a120caa81` |
| 6650 | Dialog DAT, zone 230 Southern San d'Oria | `ROM/25/39.DAT` | `d76c2d2a57fabe3698338a4036b99e6521099ca099b3b3c99cbae53b6b3a9a93` |
| 6056 | Event DAT, zone 236 Port Bastok | `ROM/21/45.DAT` | `c0e6dbad530f4645e2a35d92930ada37721c052caef47d65c426515a037adea8` |
| 6656 | Dialog DAT, zone 236 Port Bastok | `ROM/25/45.DAT` | `916ceb1213d70c164739712b9f7d9087500fa61b82f2b10abbc58dd76bb642f1` |
| 6059 | Event DAT, zone 239 Windurst Walls | `ROM/21/48.DAT` | `39dafdc1b0043a0122d5db4475d8d1127ef42743ba76f982616514049f7fc000` |
| 6659 | Dialog DAT, zone 239 Windurst Walls | `ROM/25/48.DAT` | `a83a2a391258d764d3782c9b56de2e2eb9c99483d1010721957363aad0804fab` |
| 6065 | Event DAT, zone 245 Lower Jeuno | `ROM/21/54.DAT` | `94a10cf70dffa1de440dfe728ed7d327520842626bd0643bd18908c0ce3b3956` |
| 6665 | Dialog DAT, zone 245 Lower Jeuno | `ROM/25/54.DAT` | `ed04190977b5eb3a266dbf5ab4f257491ea15e5c05c198840f586420b973375b` |
| 6066 | Event DAT, zone 246 Port Jeuno | `ROM/21/55.DAT` | `3d63c9ce05920ad6c532c87543236fb66110429eae7d1f217d9c01fd21ae2a5e` |
| 6666 | Dialog DAT, zone 246 Port Jeuno | `ROM/25/55.DAT` | `fcc5c15893b3bdbe5ad853486d260e6b676d88096df66303e93a597bda0dffa9` |
| 6067 | Event DAT, zone 247 Rabao | `ROM2/13/46.DAT` | `48f2f10b4ac1411c7867bd4ae338a4e2bedd5d71a83621b1e21e0f8e018216f8` |
| 6667 | Dialog DAT, zone 247 Rabao | `ROM2/18/52.DAT` | `9e8823357bf39259c77407f63c8c944700af5c2246b509397f71ad5a0abae1c5` |
| 6068 | Event DAT, zone 248 Selbina | `ROM/21/57.DAT` | `c12f9ee791574528e5587f283324993b9d00f56c63a1eddde3503116d0ded270` |
| 6668 | Dialog DAT, zone 248 Selbina | `ROM/25/57.DAT` | `28fd8fee5c8cfe58a94561a95981aff49cf90c46bfe0023e7adf6da49569ecb9` |
| 6069 | Event DAT, zone 249 Mhaura | `ROM/21/58.DAT` | `94aa9fdb7f58122c9672ee2817e388aff045d08094a2f0e274a01e274cc49bf4` |
| 6669 | Dialog DAT, zone 249 Mhaura | `ROM/25/58.DAT` | `daf0ab8a1db909ee7b531d8a9815e04fd840dd3c1bdf5b00dc59465d5c521a19` |
| 6070 | Event DAT, zone 250 Kazham | `ROM2/13/47.DAT` | `66dcd4006272df66982654e3c5ecac19ba37353a7c07bf45453075aedc57f952` |
| 6670 | Dialog DAT, zone 250 Kazham | `ROM2/18/55.DAT` | `ee3035cef47ed140afa96c5810b4dced0418f80e2c1114992e46d98cdcef23f8` |
| 6072 | Event DAT, zone 252 Norg | `ROM2/13/49.DAT` | `c0df887f9e449650b1a403f8f65368a0a2c76c506004d95585bb95ad5baf2b0b` |
| 6672 | Dialog DAT, zone 252 Norg | `ROM2/18/57.DAT` | `9242ceb73e593285985bf51b8fed3c9ace0008619d5c4c31c02fcb0055ba3cdf` |
| 84991 | Event DAT, zone 256 Western Adoulin | `ROM9/5/53.DAT` | `1abf7514eb9b35ba5c846a877c841602ff4a95adeb51170a98fd90d6000d7673` |
| 85591 | Dialog DAT, zone 256 Western Adoulin | `ROM9/5/101.DAT` | `9f6dfe7fa22387e4fb7ab6d749affb92bd865ccc72dcccedbf6f375d0dc4f572` |
| 84992 | Event DAT, zone 257 Eastern Adoulin | `ROM9/5/54.DAT` | `edaa07aed75855bc075de109e7aebd870fe53a39574228837333fc438f7eb697` |
| 85592 | Dialog DAT, zone 257 Eastern Adoulin | `ROM9/5/102.DAT` | `b375298518a63079f2a37fe8f35296913ab1a72a4ba654ef21ef6d8a3fdaf4cb` |

Guest functions:

| Address | Role |
| --- | --- |
| `0x100bc290` | Event VM opcode dispatch (jump table `0x100bc960`) |
| `0x100b0130` / `0x100b0150` | Opcodes `0x05` / `0x06`: store 1 / store 0 in operand 1 |
| `0x100b02a0` | Opcodes `0x3C` / `0x3D`: set / clear bit `op2` of the word array at `op1` |
| `0x100b0250` | Opcode `0x3E`: a set bit falls through (+7); a clear bit jumps to the target at +5 |
| `0x100b34e0` | Opcode `0x21`: event end; result is zone work 1 |
| `0x100b63a0` | Opcode `0x43`: tag send / wait (size 2) |
| `0x100b8f30` | Opcode `0x86`: sets an entity flag on the event actor (presentation only) |
| `0x100bba70` | Opcode `0xB1`: sub 0/1 read a client flag word; sub 2 writes the constant 1; sub 3+ do not advance |
| `0x100a03c0` | s2c `0x033`: event start; copies four 16-byte strings to the string-param table; copies eight u32 numbers only when Mode bit 3 is set |
| `0x100a02d0` | s2c `0x034`: event start; copies eight u32 numbers; does not touch the string-param table |
| `0x100a1dc0` | s2c `0x027`: zone message; String1 fills string slot 0, Num1/Num2 fill the number slots |
| `0x100a0110` | s2c `0x05D`: copies four 16-byte strings to the string-param table |

Operand encoding used below: `Zn` = zone work n (Z0 = menu result, Z1 = event result, Z2..Z9 = event params 0..7,
which are also message number params 0..7); `@0x17nn` = message params 8+nn; `Ln` = event-local work.

## 1. The title changer NPCs

Sixteen actor blocks hold the same title changer script. Each block has a short event at code offset `0x01` and the full event at `0x40`.
The opcode sequences match Moozo-Koozo at 0.89 to 0.96 similarity (difflib over opcodes). All sixteen reference the same 14 dialog
offsets from their base: +0..+5, +7..+9, +11..+15. None references +6 (8990-equivalent) or +10 (8994-equivalent).

| Zone | NPC | Actor | Block | Short / full event | Dialog base | Fee row prices (client) | LSB event / LSB costs |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 230 Southern San d'Oria | Moozo-Koozo | 17719498 | 138 | 674 / 675 | 8984 | 200..700 | 675 / 200..700 |
| 236 Port Bastok | Styi Palneh | 17743994 | 81 | 201 / 200 | 7694 | 200..700 | 200 / 200..700 |
| 239 Windurst Walls | Burute-Sorute | 17756292 | 123 | 10003 / 10004 | 7200 | 200..700 | 10004 / 200..700 |
| 245 Lower Jeuno | Tuh Almobankha | 17780843 | 96 | 10013 / 10014 | 7051 | **400..900** | 10014 / **200..600** |
| 246 Port Jeuno | Zuah Lepahnyu | 17784980 | 92 | 329 / 330 | 7027 | 200..700 | 330 / 200..700 |
| 247 Rabao | Shupah Mujuuk | 17788972 | 22 | 1010 / 1011 | 6838 | 200..700 | 1011 / 200..600 |
| 248 Selbina | Yulon-Polon | 17793090 | 58 | 10000 / 10001 | 7090 | 200..700 | 10001 / 200..600 |
| 249 Mhaura | Willah Maratahya | 17797195 | 54 | 10000 / 10001 | 7215 | 200..700 | 10001 / 200..600 |
| 250 Kazham | Eron-Tomaron | 17801240 | 26 | 10012 / 10013 | 6800 | 200..700 | 10013 / 200..600 |
| 252 Norg | Quntsu-Nointsu | 17809479 | 46 | 1010 / 1011 | 6800 | 200..700 | 1011 / 200..400 |
| 26 Tavnazian Safehold | Aligi-Kufongi | 16883823 | 82 | 343 / 342 | 6523 | 200..700 | 342 / 200..400 |
| 50 Aht Urhgan Whitegate | Koyol-Futenol | 16982123 | 65 | 645 / 644 | 1412 | 200..700 | 644 / 200..500 |
| 80 Southern San d'Oria [S] | Tamba-Namba | 17105414 | 76 | 305 / 306 | 12085 | 200..700 | no script |
| 87 Bastok Markets [S] | Bhio Fehriata | 17134098 | 109 | 166 / 167 | 12012 | 200..700 | no script |
| 94 Windurst Waters [S] | Cattah Pamjah | 17162846 | 172 | 137 / 138 | 12788 | 200..700 | no script |
| 256 Western Adoulin | Debadle-Levadle | 17825913 | 8 | 14 / 15 | 8351 | 200..700 | no script |

- The client draws all six fee rows from its own constants. A server never sends a price.
- Zone 257 Eastern Adoulin dialog `85592` holds the same bank at 8335..8350. No block in event DAT `84992` uses it as a title changer
  (block 128 references only 8346). The owner of that bank is not found.
- Zone 230 block 296 (actor 17719643, events 3524..3531) contains the operand bytes of every 8984..8994 entry at a regular
  16-byte stride near code offset `0x4199`. That pattern reads as a table, not as a title changer branch. It is not decoded further.

## 2. Branch logic (all sixteen NPCs)

Offsets are Moozo-Koozo block 138 code offsets. The other blocks differ only in offsets and constants.

### 2.1 Common opening (both events)

1. Wait 30 frames (`1C`), set the actor flag (`86`), look and talk (`1E`), then `6F`/`70` turn and wait.
2. Test param 6 (Z8) bit 30. If set, clear it and set message param 9 (`@0x1701`) to 1. Otherwise set message param 9 to 0.
   No dialog entry of this bank reads message param 9.

### 2.2 Short event (674 and equivalents)

3. If Z8 is not 0, show the opening line (+0, 8984). Then show +1 (8985) and +5 (8989). Then `20 00`, end (`21`).
4. The short event never writes Z1. LSB never starts it.

### 2.3 Full event (675 and equivalents)

3. L0 = 0 (the fee-menu hide mask). Test Z8 bit 31. If set, clear it. If clear, set L0 bit 7 (hide "Let the bard decide your title.").
4. `B1 02` stores the constant 1 in L10. If L10 is not 2, set L0 bit 8 (hide "Unlock achievement."). In this PC build the row is
   always hidden. The achievement branch (`0x299`..`0x51a`, entries +12..+15) is unreachable.
5. If Z8 is not 0, show +0 (8984). Then show +1, +2, +3 (8985..8987).
6. For each of params 0..5 (Z2..Z7): if the value equals `0xFFFFFFFE`, set L0 bit 1..6 (hide that fee row).
7. Save the six params in L1..L6. Overwrite Z2..Z7 with the six prices. The fee rows print number params 0..5.
8. Menu +4 (8988), default row 0, hide mask L0. Wait for the choice.
   - Row 0 "Nothing.": Z1 = `0x40000000`, end.
   - Rows 1..6 (tier t = row - 1): if Z9 (param 7, the gil value) < price, show +5 (8989), Z1 = `0x40000000`, end.
     Otherwise L0 = saved mask L(row), L8 = t. Zero Z2..Z9 and `@0x1700..0x1714`. Load the tier's title ids into
     message params 1..N (Z3..Z9, then `@0x1700`..). Go to step 9.
   - Row 7 "Let the bard decide your title.": show +11 (8995), +8 (8992), +9 (8993). Z1 = `0xFFFFFFFF`, end. No gil check.
9. Menu +7 (8991), default row 0, hide mask L0 (the saved tier mask). Row r shows title param r.
   - Row 0 "None.": Z1 = `0x40000000`, end.
   - Row r ≥ 1: Z1 = (t << 8) + r. Show +8 (8992), +9 (8993), end.

The script has no cancel branch of its own. A cancelled menu ends through the VM's query-cancel handling, which is not decoded here.

### 2.4 Result values (0x05B option)

| Z1 | Meaning |
| --- | --- |
| `0x40000000` | Nothing, None, or not enough gil. The client shows no charge text. |
| `(t << 8) + r` | Tier t (0..5), list position r (1..28). |
| `0xFFFFFFFF` | "Let the bard decide your title." The client has chosen nothing and checked no gil. |
| not written | Short event (674). The result is the Z1 value at event start (not decoded). |

## 3. Who decides what

| Decision | Owner | Evidence |
| --- | --- | --- |
| Song lines, menu text, row order | Client (dialog DAT) | §5 strings |
| Fee prices per row | Client constant per NPC | §1 table; `03 02 10 11 80` .. stores at `0x12f` |
| Title list per tier and its order | Client constant per NPC | §6 lists |
| Gil sufficiency | Client, against param 7 | `02 09 10 .. 03` at `0x16f` etc. |
| Fee row hidden | Server: param t == `0xFFFFFFFE` | step 6 |
| Title row hidden | Server: bit r of param t set | step 9 hide mask |
| Random row offered | Server: param 6 bit 31 | step 3 |
| Opening line shown, its title | Server: param 6 low bits (after bits 30/31 clear); 0 skips the line | step 5 |
| Name in the opening line | Server: string slot 0 (s2c 0x033 String[0], or the last 0x027/0x05D/0x033) | `<1c><00>` in +0; handlers above |
| Short vs full event | Server (event id) | §1 |
| Random title, daily limit, repeat refusal | Server only. The script has no clock or date opcode. | opcode census: no `0x83` |
| Gil charge and title change | Server, from Z1 | §2.4 |
| Announcement 8994 and 8990 | Server, as s2c 0x027 (or 0x036 for 8990) | not referenced by any event; `kuluu-next-ce2h` |
| Announcement recipients | Server; unobserved | open question |

The client sends the result and stops. Every later line, such as an announcement or a daily refusal, needs a server packet.

## 4. Server parameters (full event)

| Param | Zone work | Meaning to the client |
| --- | --- | --- |
| 0..5 | Z2..Z7 | Tier hide mask. Bit r (1..28) set hides title row r. Exactly `0xFFFFFFFE` also hides fee row t+1. Bit 0 hides "None.". |
| 6 | Z8 | Bit 31: offer the random row. Bit 30: copied to message param 9 (no reader found). Remaining value: title id for the opening line; 0 skips it. |
| 7 | Z9 | Player gil. Compared with each price. Keep it below `0x80000000`; the compare signedness is not checked. |

Strings: string slot 0 is the name in the opening line. s2c 0x033 fills it at event start. s2c 0x032 and 0x034 leave the previous content.

LSB behaviour (from `globals/title_changer.lua`), for reference only:

- It sends param 6 = 1, so the opening line names title 1 (Fodderchief Flayer) and never offers the random row.
  This explains the November observation "Fodderchief Flayer, a hero's story! The deeds of , in all their glory".
- Its masks set bits 1..28 only (at most `0x1FFFFFFE`). They never equal `0xFFFFFFFE`, so no fee row is ever hidden.
  A tier with no owned title shows its fee row and then a list with only "None.".
- It sends 0x034, so string slot 0 is stale (empty after login).
- It ignores `0xFFFFFFFF` and `0x40000000` by table lookup. It charges its own cost table, which differs from the client prices
  for Tuh Almobankha (client 400..900, LSB 200..600).

## 5. Dialog strings (zone 230, dialog `6650`)

Control codes: `<01><05><12><82><8n><80><80>` = title name from message param n; `<1c><n>` = string slot n;
`<0b>` = start of choice rows; `<0a><n>` = number param n; `<07>` = new line; `<81><f4>` = ♪.
Entries +0 and +10 were read in the banks of zones 80, 87, 94, 256 and 257 and match. The other banks were located by the same text pattern.

| Entry | Offset | Text |
| --- | --- | --- |
| 8984 | +0 | `<title p6>, a hero's story!` / `The deeds of <str0>, in all their glory♪` |
| 8985 | +1 | A traveling bard walks far and near / While wand'ring this celestial sphere / From bustling towns to godforsaken lands. / But none I love more than the swell / Inhabitants of Vana'diel, / Espec'lly when their gil comes to my hands.♪ |
| 8986 | +2 | Pay me what you think I'm worth / And songs of legend may spring forth.♪ |
| 8987 | +3 | Open your ears and take a ration / Of my melodic cantillation.♪ |
| 8988 | +4 | How much will you give the bard? Rows: 0 `Nothing.`, 1..6 `<num p0..p5> gil.`, 7 `Let the bard decide your title.`, 8 `Unlock achievement.` |
| 8989 | +5 | I cannot weave a ballad fair / Out of moonbeams and thin air.♪ |
| 8990 | +6 | This starving artist, your gil feeds / Now tell me of your mighty deeds!♪ (server only) |
| 8991 | +7 | Which title do you return to? Rows: 0 `None.`, 1..28 `<title p1..p28>.` |
| 8992 | +8 | I'll add you to my repertoire / And sing of you! So, au revoir!♪ |
| 8993 | +9 | The power of song, a mystical thing / That comes forth only when you sing. / A minstrel's job in life is never done. / So sing a doodle-doodle-lay / And be upon your merry way-- / And check your title, too, oh worthy one.♪ |
| 8994 | +10 | `<title p0>, a hero of our time!` / `The name of <str0> throughout the world will chime♪` (server only) |
| 8995 | +11 | Oh, what a soul, intrepid and bold / To care not how your name is told♪ |
| 8996..8998 | +12..+14 | Achievement unlock menus (unreachable in this build) |
| 8999 | +15 | You have no achievements to unlock. (unreachable) |

Reading of 8990 and 8994 (inference, not observed): 8990 asks for "deeds" after payment, and 8994 sings the chosen title.
Both fit a server reply to the random result `0xFFFFFFFF`. 8994 is the "throughout the world" line, so it is the nearby
announcement candidate. Its title is on number slot 0 and the name on string slot 0, which only s2c 0x027 carries together.

## 6. Title lists per NPC (client constants)

List position r is title row r and mask bit r. Positions past the list end print title 0; a server must hide them.
An "empty loader" tier has no titles; a server must send `0xFFFFFFFE` for it or the fee row leads to "None." only.

Zone 230 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 24 titles: 206, 45, 51, 54, 56, 57, 58, 59, 60, 63, 64, 65, 66, 67, 68, 69, 77, 39, 215, 290, 303, 304, 305, 894
- Tier 1, 300 gil, 20 titles: 44, 52, 55, 62, 70, 71, 72, 73, 78, 306, 307, 207, 43, 53, 61, 74, 75, 76, 79, 216
- Tier 2, 400 gil, 11 titles: 80, 48, 209, 192, 308, 375, 208, 217, 1132, 1133, 1141
- Tier 3, 500 gil, 25 titles: 382, 383, 384, 385, 386, 387, 388, 389, 390, 391, 392, 393, 394, 395, 396, 437, 438, 439, 533, 534, 844, 845, 784, 805, 980
- Tier 4, 600 gil, 20 titles: 376, 377, 378, 379, 380, 381, 399, 409, 410, 220, 223, 195, 201, 278, 224, 295, 297, 1019, 1020, 1021
- Tier 5, 700 gil, 23 titles: 226, 227, 228, 229, 230, 231, 232, 233, 234, 235, 310, 311, 312, 576, 313, 314, 315, 577, 328, 329, 330, 582, 617

Zone 236 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 20 titles: 206, 81, 83, 84, 86, 87, 88, 92, 98, 99, 100, 103, 107, 215, 291, 303, 304, 305, 374, 894
- Tier 1, 300 gil, 17 titles: 82, 85, 89, 96, 108, 104, 288, 207, 90, 91, 93, 95, 97, 101, 106, 216, 346
- Tier 2, 400 gil, 18 titles: 94, 49, 109, 210, 191, 102, 105, 208, 217, 341, 373, 371, 1129, 1134, 1140, 1146, 1147, 1148
- Tier 3, 500 gil, 14 titles: 218, 219, 198, 275, 224, 296, 298, 494, 784, 825, 980, 1022, 1023, 1024
- Tier 4, 600 gil, 22 titles: 236, 237, 238, 239, 240, 241, 242, 243, 244, 245, 313, 314, 315, 577, 316, 317, 318, 578, 322, 323, 324, 580
- Tier 5, 700 gil, 1 titles: 617

Zone 239 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 22 titles: 206, 115, 116, 120, 125, 126, 129, 132, 136, 140, 119, 111, 114, 112, 113, 215, 292, 303, 304, 305, 595, 894
- Tier 1, 300 gil, 12 titles: 117, 121, 122, 123, 133, 134, 135, 41, 207, 42, 138, 216
- Tier 2, 400 gil, 23 titles: 124, 128, 50, 46, 47, 211, 190, 337, 127, 130, 131, 137, 139, 187, 188, 189, 118, 208, 217, 338, 343, 1130, 1131
- Tier 3, 500 gil, 23 titles: 221, 222, 197, 203, 171, 260, 283, 284, 224, 287, 263, 256, 293, 294, 299, 424, 784, 945, 947, 980, 1025, 1026, 1027
- Tier 4, 600 gil, 26 titles: 246, 247, 248, 249, 250, 251, 252, 253, 254, 255, 319, 320, 321, 579, 325, 326, 327, 581, 331, 332, 333, 583, 334, 335, 336, 584
- Tier 5, 700 gil, 2 titles: 617, 620

Zone 245 (prices 400, 500, 600, 700, 800, 900):
- Tier 0, 400 gil, 15 titles: 369, 370, 155, 143, 142, 145, 151, 152, 154, 158, 161, 165, 144, 901, 1051
- Tier 1, 500 gil, 18 titles: 147, 148, 149, 153, 156, 157, 159, 160, 214, 213, 212, 342, 411, 541, 586, 587, 1116, 1142
- Tier 2, 600 gil, 20 titles: 141, 146, 150, 162, 164, 166, 163, 340, 344, 345, 420, 423, 505, 521, 522, 523, 524, 525, 526, 597
- Tier 3, 700 gil, 25 titles: 196, 199, 167, 289, 170, 168, 169, 400, 300, 301, 302, 432, 421, 527, 528, 588, 589, 592, 596, 738, 739, 1028, 1029, 1030, 1032
- Tier 4, 800 gil, 24 titles: 611, 615, 981, 982, 983, 984, 985, 986, 987, 988, 989, 990, 991, 992, 993, 994, 995, 996, 997, 998, 999, 1000, 1001, 1002
- Tier 5, 900 gil, 2 titles: 1074, 1076

Zone 246 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 11 titles: 630, 631, 632, 633, 634, 635, 636, 637, 638, 733, 734
- Tier 1, 300 gil, 8 titles: 742, 743, 744, 745, 746, 752, 753, 754
- Tier 2, 400 gil, 27 titles: 658, 659, 660, 679, 680, 681, 682, 683, 684, 685, 686, 687, 688, 689, 690, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 704, 714
- Tier 3, 500 gil, 23 titles: 661, 662, 663, 664, 665, 666, 725, 726, 727, 728, 729, 740, 741, 747, 755, 1120, 1121, 1122, 1123, 1124, 1125, 1126, 1127
- Tier 4, 600 gil, 21 titles: 642, 643, 644, 645, 647, 649, 650, 651, 654, 655, 656, 657, 667, 668, 669, 670, 671, 672, 673, 674, 675
- Tier 5, 700 gil, 28 titles: 640, 641, 646, 648, 652, 653, 676, 677, 678, 703, 702, 701, 705, 706, 707, 708, 709, 710, 715, 716, 717, 718, 719, 731, 732, 730, 1040, 1041

Zone 247 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 8 titles: 265, 402, 264, 272, 262, 372, 973, 975
- Tier 1, 300 gil, 1 titles: 277
- Tier 2, 400 gil, 20 titles: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20
- Tier 3, 500 gil, 28 titles: 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 804, 806, 826, 946
- Tier 4, 600 gil, 24 titles: 448, 449, 450, 451, 452, 453, 454, 455, 456, 457, 458, 459, 460, 461, 462, 463, 464, 465, 466, 467, 468, 469, 470, 1031
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 248 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 9 titles: 172, 176, 177, 173, 425, 426, 427, 428, 1149
- Tier 1, 300 gil, 12 titles: 179, 180, 178, 174, 412, 413, 414, 415, 419, 430, 435, 436
- Tier 2, 400 gil, 20 titles: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20
- Tier 3, 500 gil, 28 titles: 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 804, 806, 826, 946
- Tier 4, 600 gil, 24 titles: 448, 449, 450, 451, 452, 453, 454, 455, 456, 457, 458, 459, 460, 461, 462, 463, 464, 465, 466, 467, 468, 469, 470, 1031
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 249 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 5 titles: 181, 182, 183, 184, 1149
- Tier 1, 300 gil, 8 titles: 185, 186, 279, 412, 413, 414, 415, 431
- Tier 2, 400 gil, 20 titles: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20
- Tier 3, 500 gil, 28 titles: 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 804, 806, 826, 946
- Tier 4, 600 gil, 24 titles: 448, 449, 450, 451, 452, 453, 454, 455, 456, 457, 458, 459, 460, 461, 462, 463, 464, 465, 466, 467, 468, 469, 470, 1031
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 250 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 3 titles: 303, 304, 305
- Tier 1, 300 gil, 7 titles: 274, 273, 285, 259, 258, 286, 257
- Tier 2, 400 gil, 20 titles: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20
- Tier 3, 500 gil, 28 titles: 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 804, 806, 826, 946
- Tier 4, 600 gil, 24 titles: 448, 449, 450, 451, 452, 453, 454, 455, 456, 457, 458, 459, 460, 461, 462, 463, 464, 465, 466, 467, 468, 469, 470, 1031
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 252 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 17 titles: 268, 193, 271, 270, 266, 267, 938, 976, 977, 978, 1046, 1047, 1048, 1049, 1050, 1138, 1139
- Tier 1, 300 gil, 9 titles: 261, 269, 276, 200, 202, 280, 281, 282, 309
- Tier 2, 400 gil, 6 titles: 32, 33, 34, 35, 36, 37
- Tier 3, 500 gil, 28 titles: 786, 787, 788, 789, 790, 791, 785, 792, 827, 834, 835, 940, 941, 942, 943, 944, 949, 950, 955, 956, 957, 958, 959, 960, 961, 962, 963, 964
- Tier 4, 600 gil, 26 titles: 952, 953, 954, 965, 951, 968, 969, 970, 971, 1003, 1004, 1005, 1006, 1007, 1008, 1009, 1013, 1014, 1015, 1016, 1017, 1018, 1033, 1034, 1039, 1077
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 26 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 7 titles: 339, 397, 418, 416, 417, 433, 434
- Tier 1, 300 gil, 17 titles: 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368, 398, 401
- Tier 2, 400 gil, 10 titles: 347, 348, 349, 350, 351, 352, 353, 403, 404, 422
- Tier 3, 500 gil, 6 titles: 797, 798, 801, 966, 967, 1012
- Tier 4, 600 gil, 0 titles: (empty loader)
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 50 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 22 titles: 440, 441, 442, 443, 447, 484, 485, 486, 487, 488, 489, 492, 493, 501, 507, 508, 509, 532, 603, 1135, 1136, 1137
- Tier 1, 300 gil, 28 titles: 444, 445, 446, 490, 491, 496, 497, 502, 506, 519, 483, 495, 498, 499, 500, 503, 504, 510, 511, 512, 513, 514, 515, 516, 517, 518, 531, 520
- Tier 2, 400 gil, 22 titles: 480, 481, 482, 471, 472, 473, 474, 475, 476, 477, 478, 479, 544, 545, 529, 530, 549, 558, 624, 625, 626, 724
- Tier 3, 500 gil, 10 titles: 735, 748, 749, 750, 751, 799, 800, 1010, 1035, 1037
- Tier 4, 600 gil, 0 titles: (empty loader)
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 80 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 10 titles: 540, 536, 593, 594, 601, 602, 613, 621, 629, 1143
- Tier 1, 300 gil, 8 titles: 542, 598, 610, 616, 622, 639, 736, 737
- Tier 2, 400 gil, 27 titles: 546, 547, 548, 550, 551, 552, 609, 553, 554, 555, 556, 557, 559, 560, 623, 562, 563, 564, 565, 566, 567, 561, 900, 1052, 1053, 1054, 1055
- Tier 3, 500 gil, 25 titles: 591, 568, 569, 570, 571, 572, 573, 574, 575, 711, 712, 713, 720, 721, 722, 723, 907, 1036, 1038, 1056, 1057, 1058, 1059, 1060, 1061
- Tier 4, 600 gil, 23 titles: 810, 811, 812, 813, 814, 815, 816, 817, 818, 819, 820, 821, 822, 823, 824, 1011, 1062, 1063, 1064, 1065, 1066, 1067, 1068
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 87 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 8 titles: 539, 535, 537, 585, 599, 614, 618, 627
- Tier 1, 300 gil, 8 titles: 542, 598, 610, 616, 622, 639, 736, 737
- Tier 2, 400 gil, 27 titles: 546, 547, 548, 550, 551, 552, 609, 553, 554, 555, 556, 557, 559, 560, 623, 562, 563, 564, 565, 566, 567, 561, 900, 1052, 1053, 1054, 1055
- Tier 3, 500 gil, 25 titles: 591, 568, 569, 570, 571, 572, 573, 574, 575, 711, 712, 713, 720, 721, 722, 723, 907, 1036, 1038, 1056, 1057, 1058, 1059, 1060, 1061
- Tier 4, 600 gil, 23 titles: 810, 811, 812, 813, 814, 815, 816, 817, 818, 819, 820, 821, 822, 823, 824, 1011, 1062, 1063, 1064, 1065, 1066, 1067, 1068
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 94 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 7 titles: 543, 538, 590, 600, 612, 619, 628
- Tier 1, 300 gil, 8 titles: 542, 598, 610, 616, 622, 639, 736, 737
- Tier 2, 400 gil, 27 titles: 546, 547, 548, 550, 551, 552, 609, 553, 554, 555, 556, 557, 559, 560, 623, 562, 563, 564, 565, 566, 567, 561, 900, 1052, 1053, 1054, 1055
- Tier 3, 500 gil, 25 titles: 591, 568, 569, 570, 571, 572, 573, 574, 575, 711, 712, 713, 720, 721, 722, 723, 907, 1036, 1038, 1056, 1057, 1058, 1059, 1060, 1061
- Tier 4, 600 gil, 23 titles: 810, 811, 812, 813, 814, 815, 816, 817, 818, 819, 820, 821, 822, 823, 824, 1011, 1062, 1063, 1064, 1065, 1066, 1067, 1068
- Tier 5, 700 gil, 0 titles: (empty loader)

Zone 256 (prices 200, 300, 400, 500, 600, 700):
- Tier 0, 200 gil, 28 titles: 836, 837, 838, 839, 840, 841, 842, 843, 848, 850, 853, 854, 855, 856, 857, 862, 867, 872, 877, 882, 888, 887, 849, 892, 893, 897, 898, 899
- Tier 1, 300 gil, 28 titles: 858, 863, 868, 873, 878, 883, 889, 890, 891, 902, 903, 904, 905, 895, 896, 906, 908, 913, 918, 919, 922, 923, 924, 925, 926, 935, 972, 974
- Tier 2, 400 gil, 28 titles: 859, 864, 869, 874, 879, 884, 909, 914, 920, 807, 927, 928, 929, 930, 931, 932, 933, 934, 936, 937, 939, 979, 1044, 1045, 1117, 1118, 1119, 1128
- Tier 3, 500 gil, 27 titles: 756, 757, 761, 762, 763, 846, 847, 764, 860, 865, 870, 875, 880, 885, 765, 766, 767, 768, 769, 783, 793, 910, 915, 921, 802, 808, 980
- Tier 4, 600 gil, 26 titles: 758, 759, 760, 851, 852, 861, 866, 871, 876, 881, 886, 794, 795, 796, 911, 916, 803, 809, 831, 828, 829, 830, 832, 833, 1144, 1145
- Tier 5, 700 gil, 9 titles: 912, 917, 948, 1069, 1070, 1071, 1072, 1073, 1075

## 7. Kuluu comparison (source only, commit `3700db06`)

| Element | Reference | Kuluu | Assessment |
| --- | --- | --- | --- |
| `IF` kinds 0/1/3, `3C`/`3D` bit array, `3E` bit test, `05`/`06`, `07`, `10` SHL | As §2 | `op_if`, `op_bitarray_write`, `op_bit_test` and the arithmetic ops in `ffxi-event/src/vm.rs` follow the same rules | Same by reading |
| `24` query + `25` wait, hide mask at +5 | Row hidden when its mask bit is set | `OP_QUERY` builds `EventChoice` with `hide_mask` from +5 | Same by reading |
| Message params 8+ at `@0x1700` | Title rows 8..28 read them | `getworkofs` maps `PARAM_EXT_BASE` 0x1700, length 32 | Same by reading |
| `B1 02` | Writes 1 to L10 | No handler; skipped by size 4. L10 stays 0 | Same outcome: both values are not 2, so row 8 stays hidden |
| `86` | Actor flag (presentation) | No handler; skipped by size 6 | Presentation only; not scored here |
| `21` event end, result Z1 | Sent in 0x05B | `request_completion`, `completion_result` reads zone work 1 | Same by reading |
| `<01><05><12>` title code | Title name of param n | `INLINE_KIND_TITLE` 0x12; test at `kuluu-session/src/event_dialog.rs` (Moozo-Koozo frame) | Matched on the opening line (`docs/title-changer-retrial-20261130.json`) |
| `<1c><00>` in event text | String slot 0 from 0x033 String[0], or the last 0x027/0x05D/0x033 | Decoded as `{ChocoboName:0}`; `clear_event_chocobo_names` prints an empty string. `decode_event_0x033` parses the strings, but `EventTrigger` drops them | Same for LSB 0x034 (empty). Differs when a server sends 0x033 with a name |
| 0x033 numbers | Copied only when Mode bit 3 is set | `decode_event_0x033` always reads eight numbers at body +76 | Possible difference when Mode bit 3 is clear; unobserved |
| 8994 / 8990 via 0x027 | String1 fills slot 0, Num1[0] fills number slot 0 | `ZoneMessage.actor` resolves `{ChocoboName:N}`; fixtures from `kuluu-next-ce2h` | Unpaired |

## 8. Suggested scorecard rows

All rows start `open` (unpaired). The reason class is a proposal for the owner of the scorecard.

| Scenario | Status | Reason class |
| --- | --- | --- |
| Fee menu hides the fee row of a tier whose param equals `0xFFFFFFFE` | open | undecided |
| Fee menu offers row 7 "Let the bard decide your title." when param 6 bit 31 is set, and hides it when clear | open | undecided |
| Row 7 shows 8995, 8992, 8993 and returns `0xFFFFFFFF` with no gil check | open | undecided |
| A fee row with gil (param 7) below its price shows 8989 and returns `0x40000000` | open | undecided |
| Title menu 8991 hides rows by the tier mask bits and returns `(t << 8) + r` | open | undecided |
| Opening line 8984 is skipped when param 6 is 0 and names the param 6 title otherwise | open | undecided |
| Opening line names the player from 0x033 String[0] (`<1c><00>`) | open | needs-fix candidate: Kuluu drops 0x033 strings and prints empty |
| Short event (674) shows 8984 (if param 6 ≠ 0), 8985, 8989 and ends | open | undecided |
| Nearby announcement 8994 by 0x027 to the payer and to a nearby observer: text, speaker, chat channel, order after the event end | open | undecided |
| 8990 by 0x027 (or 0x036): text and speaker | open | undecided |
| Daily random selection: first draw, same-day repeat, next day | open | undecided; server-only, needs a provider that keeps daily state |
| Achievement row 8 is never offered in this build | open | undecided (expected matched: both clients hide it) |

## 9. Open questions

1. Retail parameters: which param 6 title retail sends (current title, or the last bard title) and whether it sets bit 30.
2. Message param 9 (bit 30): no reader found in this bank. Another bank or a code path may read it.
3. Retail packet: 0x033 with the name, or 0x034. Only 0x033 makes the opening line name the player.
4. Server reply to `0xFFFFFFFF`: which of 8990 and 8994 follows, and with which packet. The script shows the farewell lines before the result.
5. Announcement recipient set and range, and its chat channel. The `kuluu-next-ce2h` fixtures fix Type 0 as a probe only.
6. Zone 257 Eastern Adoulin holds the bank at 8335 but no title changer event uses it.
7. Whether LSB title list order matches the client lists in §6 for every NPC. A mismatch makes LSB set a different title from the one shown.
   Moozo-Koozo row 2 = title 45 matched in November; the other NPCs are not checked.
8. Opcode `0x43` (tag send and wait) appears only on the unreachable achievement path. It is not needed for this gap.

## 10. Trial recipe for `kuluu-next-9mxi`

Fixture `title-npc-talk-674-675` (zone 230, Moozo-Koozo 17719498, stage `83.91, -0.011, 117.566, 29`). Its current steps
put bit 31 on param index 7 and index 6. This research shows that index 6 (0-based) is the random flag and index 7 is gil.
Replace the steps with the parameter sets below. Each set is one Talk. Use 0-based param indices.
Lease a payer and a nearby observer character first.

Title names: 206 = New Adventurer, 45 = Bean Cuisine Salter (November observation). Tier 0 list: position 1 = 206, position 2 = 45.

| Step | Event | p0 | p1..p5 | p6 | p7 | Inputs | Expected (both clients) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A | 675 | `0xFFFFFFF8` | `0xFFFFFFFE` | `0x800000CE` | 1000 | Talk, read all, pick row 7 | 8984 "New Adventurer, a hero's story! / The deeds of , in all their glory♪"; 8985; 8986; 8987; menu 8988 rows `Nothing.`, `200 gil.`, `Let the bard decide your title.`; then 8995, 8992, 8993; 0x05B option `0xFFFFFFFF` |
| B | 675 | `0xFFFFFFF8` | `0xFFFFFFFE` | `0x000000CE` | 1000 | Talk, pick `200 gil.` | Row 7 absent. Menu 8991 rows `None.`, `New Adventurer.`, `Bean Cuisine Salter.`; pick `Bean Cuisine Salter.` → 8992, 8993; option `0x00000002` |
| C | 675 | `0xFFFFFFF8` | `0xFFFFFFFE` | `0x000000CE` | 100 | Talk, pick `200 gil.` | 8989; option `0x40000000` |
| D | 675 | `0xFFFFFFF8` | `0x1FFFFFFE` | `0` | 1000 | Talk, pick `Nothing.` | No 8984. Fee rows 200..700 all shown; option `0x40000000` |
| E | 674 | 0 | 0 | `0x000000CE` | 0 | Talk | 8984, 8985, 8989; end with no menu |
| F | 0x027 inject | — | — | — | — | after step A, in payer and observer | `title-announce-0x027-8994` (Num1[0] = 45, String1 `Bardprobe`): "Moozo-Koozo : Bean Cuisine Salter, a hero of our time! / The name of Bardprobe throughout the world will chime♪"; then `title-announce-0x027-8990` |
| G | 675 via 0x033 | as A | as A | as A | as A | only if the provider can send s2c 0x033 with String[0] `Bardprobe` and Mode bit 3 | Reference: "…The deeds of Bardprobe, in all their glory♪". Kuluu at `3700db06` is expected to print an empty name |

- Mask `0xFFFFFFF8` has bits 0, 1 and 2 clear: "None." and tier 0 positions 1 and 2 are visible. It is not `0xFFFFFFFE`, so fee row 1 shows.
- Run steps A to E before any 0x027 injection, so string slot 0 is empty in both clients.
- The overlay replaces the NPC script. Its `onEventFinish` must only log the option; it must not charge gil or change the title.
- Capture: each dialog frame, both menus with row order and default row, the 0x05B option, gil before and after, and observer chat.
- The daily random scenario needs a provider that keeps per-character date state. The overlay cannot score it; keep that row open.
