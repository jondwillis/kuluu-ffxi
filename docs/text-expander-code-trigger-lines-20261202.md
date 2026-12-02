# Text expander codes: concrete lines and stock-LSB triggers, static survey (2026-12-02)

Survey by survey-e1c4-zz55 for Beads kuluu-next-yxn4.73, .76, .77, .78 and .79.
Static work only. No client, lease or trial server run. No Kuluu source changed.
It builds on `docs/sysmes-7f-b7-research-20261202.md` (E3 inventory).

## Provenance

| Item | Value |
| --- | --- |
| Host | JonathaMini8044 (Mac mini) |
| Game | `build/game-installs/30261102_0` (same install as the E3 research) |
| Zone dialog | Dialog file `zone + 6420` (zone < 256) or `zone + 85335`, resolved through VTABLE/FTABLE. Entry index equals the LSB message id (checked: Bastok Markets entry 6395 is "Obtained: ..." = `ITEM_OBTAINED`). |
| Zones scanned | The 299 zones that have a `vendor/server/scripts/zones/*/IDs.lua`. Zone 580 (the E3 note on 0xB4) has no stock LSB script, so it is not listed. |
| Server scripts | `vendor/server` holds only `IDs.lua` files. The NPC Lua came from the running trial image `xi-trial-map-1:/server/scripts` (image `ghcr.io/landsandboat/server@sha256:3177d4f6...`, read-only copy). Its `IDs.lua` files are byte-identical to the vendored ones. NPC positions come from `vendor/server/data/zones/*/npcs.yaml`. |
| Event to text mapping | A throwaway probe drove the `ffxi-event` VM over every event of each zone's event DAT with trigger parameters all 0, 1 or 2 and menu choice 0..3. It recorded which events show a target line. The probe file was deleted. |
| Confidence | "VM-reached" means the VM printed the line for that actor and event id. It does not prove the stock LSB script reaches it with its real parameters. Each row states what is unchecked. |

Entry texts below use `{7F XX p}` for an auto code with parameter byte `p`. `<..>` is a raw byte.
`E[p]` is the event parameter array (set by `startEvent` parameters). `B[p]` is the battle array.

## Summary

| Code | Bead | Lines found | Stock-LSB trigger |
| --- | --- | --- | --- |
| 0x93 | .73 | 24 entries in 18 zones | None. Client or server-string context only. |
| 0x95, 0x96 | .76 | 6 debug or error entries | None. |
| 0xA4..0xA8 | .77 | 6 entries, all debug or Legion text | None found. |
| 0xAB, 0xAC | .77 | about 550 entries | Yes: ENM timer NPCs (Zebada, Morangeart) and Ru'Lude Ballista chevron NPCs. |
| 0xB4 | .78 | 1 entry (zone 280 entry 7592) | None. |
| 0x80 | .79 | 31706 entries | Yes: any item or key item gain line. Mode 2 only in Escha zones. |
| 0x81 | (E3 row) | 18 entries in 3 towns | Yes in principle: Linkshell Concierge. Line reach not VM-confirmed. |

## 0x93 (Bead .73): line string argument, 2 bytes

All 24 entries have the shape `7F 93 <literal>`. The byte after 0x93 is real text (a space or a comma).
Kuluu skips three bytes and loses that character.

| Zone (id) | Entry | Raw bytes around the code | Expected text (name argument N) |
| --- | --- | --- | --- |
| East Ronfaure (101) | 11011 | `21 20 49 27 6d 20 7f 93 2c 20 79 6f 75 72` ("! I'm " + code + ",") | `Hi there! I'm N, your friendly neighborhood smile sergeant!` + newline + `I'm in charge of running the [beginner/intermediate/advanced] level Smilebringer Boot Camp in this area.` |
| La Theine Plateau (102) 11262, South Gustaberg (107) 11041, Konschtat Highlands (108) 10924, Rolanberry Fields (110) 10911, Batallia Downs (105) 11120, East Sarutabaruta (116) 11091, Tahrongi Canyon (117) 10962, Sauromugue Champaign (120) 10950 | as listed | same bytes | same text |
| Diorama Abdhaljs-Ghelsba (43) 7417/7418, Jugner Forest (104) 7494/7495, Meriphataud (119) 7595/7596, Pashhow (109) 7595/7596, Ru'Lude Gardens (243) 11928/11929 | as listed | `1e 05 7f 93 1e 01 20 6f 66 20` | 7417: `N of the opposing forces has obtained E[0] Petra(s)! Now is the time to attack!` |
| Abdhaljs Isle-Purgonorgo (44) | 7472, 7475, 7476 | `7f 93 20 68 61 73 20 63 ...` | 7472: `N has captured the Flamme from the Wyverns' Flammen-Brenner! ...` |
| Aht Urhgan Whitegate (50) | 9706, 9707 | `7f 93 20 68 61 73 20 65 ...` | `N has entered the hostel.` / `N has left the hostel.` |

Stock-LSB triggers: none. No script references these entries or an `ID.text` name near them.
The probe found no VM path to them. The argument is a chat-style string supplied with the message (context +0xc10),
not an event parameter. The smile sergeant and Besieged lines belong to features absent from stock LSB.
No zone-dialog trigger exists on the trial server. A trial needs a custom server packet. Record as `no-stock-trigger`.
Expected reference check: with N = "Kuluu", `Hi there! I'm Kuluu, your friendly neighborhood smile sergeant!` (comma kept).

## 0x95 and 0x96 (Bead .76): hex and binary of E[p]

| Zone | Entry | Raw bytes | Expected text |
| --- | --- | --- | --- |
| Most towns, for example Bastok Markets (235) | 6374 (Windurst Woods 6533, Southern San d'Oria 6418) | `7f 95 00` inside `==== WARNING <81>Faddr.(` | `==== WARNING` + fullwidth colon + `addr.($<hex of E[0]>)=<E[1]> ====`. Client error text. |
| GM Home (210) | 7492 | `7f 95 00 ... 7f 96 00` | `New macro check.` newline `Base-16 (hexadecimal): $<hex>` newline `Base-2 (binary): %<bin>` |
| GM Home (210), Lower Jeuno (245) | 7605, 9795 | `7f 95 00 20 7f 95 01 20 7f 95 02 20 7f 95 03` | four `$hex` words |
| GM Home (210), Lower Jeuno (245) | 7606, 9796 | `7f 96 00 20 7f 96 01 20 7f 96 02 20 7f 96 03` | four `%binary` words |
| Port Jeuno (246) | 9461 | `7f 95 00` after `ERROR CODE: ` | `ERROR CODE: $<hex E[0]> / uid: <E[1]>` |
| Mog Garden (280) | 7567 | `7f 96 00 ... 7f 96 03` | binary words with `0:`..`3:` labels |

Stock-LSB triggers: none. These are debug or error strings. No NPC script sends them.
Zone 210 (GM Home) exists in stock LSB, but no NPC there uses entries 7492, 7605 or 7606.
Format rule (E3): `$` plus hex, `%` plus binary. Digits case and padding are not observed.

## 0xA4..0xA8 (Bead .77): minute, second and zero-padded date fields

| Zone | Entry | Raw bytes | Expected text (E[0] = T) |
| --- | --- | --- | --- |
| Rolanberry Fields (110) | 12275 | `3a 20 7f a3 00 3a 7f a4 00 3a 7f a5 00 2e` | `Month: M, Day: D, Year: Y` newline `Time: h:m:s.` fields of T+0x3c307d70 |
| Maquette Abdhaljs-Legion A (183) / B (287) | 7094 | same | same |
| Port Jeuno (246) | 9458 | `7f a3 00 3a 7f a4 00 3a 7f a5 00` | `DEBUG: Explosion count time: h:m:s` |
| Walk of Echoes (182) | 7283, 7284 | `7f a0 00 2f 7f a6 00 2f 7f a7 00 20 7f a8 00 3a 7f a9 00 3a 7f aa 00` | `now :Y/MM/DD hh:mm:ss` with `%02d` fields. 7283 repeats for E[1], E[2], E[3] (`next`, `exit`). |
| Abyssea Attohwa (215) | 8370 | same pattern | `time : Y/MM/DD hh:mm:ss` |
| Mog Garden (280) | 7570 | `7f a7 00 20 8e 9e 81 46 ...` | Japanese-labelled date line (Shift-JIS) |

Worked example for the field values: T = 0 gives Unix time 1009810800. That is 2001-12-31 15:00:00 UTC, or 2002-01-01 00:00:00 JST.
Whether the reference formats local time or a fixed zone is not observed (E3 Q6 area). A paired trial must record it.
Stock-LSB triggers: none. Legion (Rolanberry 12275), Walk of Echoes, Abyssea debug time and the Port Jeuno debug line
have no script. No VM path reached them. Mark `no-stock-trigger`.

## 0xAB and 0xAC (Bead .77): Earth and Vana'diel date strings of E[p]

E[p] holds a time value in seconds. LSB passes `VanadielTime()` or a stored timer as `startEvent` parameter 0.
The LSB comment says "Both Vanadiel time and unix timestamps are based on seconds. Add the difference to the event."
The client adds 0x3c307d70 (1009810800) and prints a string. The format of both strings is not yet observed (E3 Q6).

### Best stock-LSB triggers

| Zone | NPC (script) | Position | Trigger | Entry | Raw bytes around code | Line | LSB script |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Uleguerand Range (5) | Zebada, actor 16798140 | -308.1, -41.1, -570.1 | Talk with char var `[ENM]ZephyrFan` >= `VanadielTime()` and no Zephyr Fan key item. `startEvent(15, cooldown)`. VM-reached. | 7410 | `75 6e 74 69 6c 20 7f ac 00 20 28 7f ab 00` | `That beast probably won't come out of its cave until <AC E[0]> (<AB E[0]> Earth time), if it even comes out at all!` | `scripts/zones/Uleguerand_Range/npcs/Zebada.lua` |
| Tavnazian Safehold (26) | Morangeart, actor 16883835 | -74.3, -23.8, -28.5 | Needs COP mission past AN_ETERNAL_MELODY, no Monarch Beard key item, char var `[ENM]MonarchBeard` >= `VanadielTime()`. `startEvent(522, cooldown)`. VM-reached. | 11511 | `7f ac 00 20 28 7f ab 00` | `But I sense that it won't be long before the beast rears its head once more. It might be as soon as <AC E[0]> (<AB E[0]> Earth time)!` | `scripts/zones/Tavnazian_Safehold/npcs/Morangeart.lua` |
| Ru'Lude Gardens (243) | High Wind 17772557 / Rainhard 17772558 | 2.4, -5.0, 68.7 / -2.4, -5.0, 68.7 | Talk. `startEvent(164, 1 or 0)` / `startEvent(165, ...)`. No state needed. VM-reached with all-zero parameters only. LSB sends no time value, so E[6] is 0. Unchecked with the real parameters. | 11997 | `7f ac 06 20 28 56 61 6e 61 27 64 69 65 6c 29 2c 20 6f 72 20 7f ab 06` | `You currently possess <item E[..]>.` newline `Ballista regulations allow you to wear that chevron until <AC E[6]> (Vana'diel), or <AB E[6]> (Earth).` | `scripts/zones/RuLude_Gardens/npcs/High_Wind.lua`, `Rainhard.lua` |

Recipe for the Zebada line (no quest state): GM-teleport to Uleguerand Range, give Handful of Chamnaet Ice, trade it to Zebada
(event 13: key item and cooldown set), remove the Zephyr Fan key item, talk again. This shows event 15 with the stored timer.
Set the timer with a known value to get a predictable string: `[ENM]ZephyrFan` = `VanadielTime()` + N seconds.
Expected strings: not observed. Collect with the reference first (open question E3 Q6).

### VM-reached lines whose Lua does not start the event

These lines are reached by NPC events whose stock script does not start that event, or the NPC has no script.
They are not stock triggers. Listed so nobody retries them.

| Zone | NPC | Event | Entries | Reason |
| --- | --- | --- | --- | --- |
| Upper Jeuno (244) | Afdeen | 178 | 10973, 10975, 11001, 11002, 11004 (Isle reservation) | Lua starts event 179 only. |
| Ru'Lude Gardens (243) | Tillecoe, Jamal, Chapi Galepilai | 70, 95, 96, 166, 10246, 13 | 12806..12860 (Diorama reservation) | No Lua script for these NPCs. |
| Northern San d'Oria (231) | Excenmille | 32 | 7747, 7748, 13247, 13248 (Ballista entry) | Lua starts other events. |
| Aht Urhgan Whitegate (50) | Door: Kokba Hostel (`_1e6`) | 70 | 9726, 9732 | Lua starts event 70, so this one is a candidate. It reaches `A reservation under the name of <name> has already been made for <AB E[4]>.` The line needs a hostel reservation parameter. The raw bytes `87 b2 08 87 b3` around the name are an unidentified marker pair. Unchecked. |
| Metalworks (237), Heavens Tower (242), Abdhaljs/Diorama Heralds (43, 44), Jugner Forest (104) and other Ballista zones | Invincible Shield, Mhabi Molkot, Herald, Marshal | various | 7122/7123, 8801/8802, 7345..7369 and others | No Lua script. |
| Southern San d'Oria [S] (80), Bastok Markets [S] (87), Windurst Waters [S] (94) | Miliart, Millard, Mindala-Andola | 110, 13, 13 | 12964, 12404, 12961 (Sigil expiry) | Lua exists but its events do not match. Not VM-checked with real state. |

## 0xB4 (Bead .78): gil amount of B[p]

One entry only in the stock-LSB zones: Mog Garden (280) entry 7592, raw `47 49 4c 3a 7f b4 00 7f 31 00 07`, text `GIL:<B[0]>`.
Stock-LSB triggers: none. Mog Garden has no script that sends it, and no VM path reached it. The E3 note lists zones 280 and 580;
zone 580 is outside the stock LSB set.
The basic-message uses are the real source of the code: `ROM/27/72.DAT` entries 129, 565, 582 and 790, and `ROM/27/76.DAT` entry 12.
Those are server-sent basic messages and need no zone NPC. The cheapest trial uses them (for example a message 129 packet).
The text of those basic messages was not decoded in this survey.

## 0x80 (Bead .79): case modes

Raw shape: `7f 80 01` then an item reference (`01 05 <class> 82 <index> 80 80 80`). Mode 1 is used by 31695 occurrences. Mode 2 by 11.
Mode 2 occurs only in Escha - Ru'Aun (zone 289), entry 7621 `Mercy: 7f 80 02 01 05 35 82 80 ...` and similar lines.
Stock LSB has `Escha_RuAun` scripts, but no NPC reaches 7621 in the probe. Mode 2 has no stock trigger.
Modes 3 and 4 do not occur in zone dialog.

Mode 1 triggers (any zone, no state; all use the LSB `ID.text` names):

| Line | ID name | Entry in Bastok Markets (235) | Raw bytes | Trigger | Expected text |
| --- | --- | --- | --- | --- | --- |
| Item gain | `ITEM_OBTAINED` | 6395 | `Obtained: 7f 80 01 01 05 23 82 80 80 80 . 7f 31 00 07` | GM `!additem <id>` or any trade reward (`player:addItem` + `messageSpecial`). | `Obtained: <item>.` |
| Key item gain | `KEYITEM_OBTAINED` | 6398 | `... 7f 80 01 01 05 33 82 ...` | GM `!addkeyitem` | `Obtained key item: <key item>.` |
| Key item loss | `KEYITEM_LOST` | 6399 | same shape | GM `!delkeyitem` | `Lost key item: <key item>.` |
| Conquest map shop | `CONQUEST_BASE` + 160 | 6765 | `7f 80 01 01 05 33 82 81 80 80 ( 0a 11 gil)` | Talk to a map NPC (Bastok Markets map seller) | menu rows `<map> (<price> gil).` |

The item-name case rule (Q2) is not observed: the DAT item name may start in lower case, and mode 1 decides the first letter.
Collect one paired `Obtained: <item>.` capture from the reference for an item whose DAT name starts in lower case. Compare with Kuluu.

## 0x81 (E3 row): linkshell name record E[p]

| Zone | Entries | Raw bytes | Expected text |
| --- | --- | --- | --- |
| Northern San d'Oria (231) | 19323..19327, 19352 | 19324: `4c 53 30 3a 20 7f 81 00 2e 7f 31 00 07` | `LS0: <name>.` / `LS1: <name>.` / `<name>, correct?` / `LS0: <name> (No sending).` / `Information for <name>:` ... |
| Bastok Mines (234) | 16993..16997, 17022 | same shapes | same |
| Windurst Walls (239) | 11286..11290, 11315 | same shapes | same |

Trigger: talk to the Linkshell Concierge. `scripts/globals/linkshell_concierge.lua` starts event 6100 with
`(0, gil, 0, 0, 0, caps, slotCount, ls1Key)` and answers menu updates with `sendLinkshellConcierge`.
Position: Northern San d'Oria actor 17723854 at 76.3, 0.0, 9.7; Bastok Mines actor 17736070 at 115.9, 1.0, -90.3;
Windurst Walls actor 17756510 at -220.6, 0.5, -136.8.
State: equip a linkshell or linkpearl in the LS1 slot (key `ls1Key`), and the character must be 45 days old for registration
(`LINK_CONCIERGE_AGE_REQ`, a GM can change the create time). The probe could not reach these lines, because the name records come from a server packet (s2c 0x048).
Reachability of each line is unverified. Name text: the linkshell name in the packet (E3 Q7: record layout not confirmed).
LSB scripts: `scripts/zones/{Northern_San_dOria,Bastok_Mines,Windurst_Walls}/npcs/Linkshell_Concierge.lua`.

## Codes with no stock-LSB trigger

0x93 (all), 0x95 and 0x96 (all), 0xA4..0xA8 (all), 0xB4 (zone dialog), 0x80 mode 2.
For these, use basic-message packets from a custom server, or the reference with a scripted packet.
Record each as `no-stock-trigger`. They are not blocked: the reference can be driven locally.

## Suggested first trial per Bead

| Bead | Best first trigger |
| --- | --- |
| .73 (0x93) | No stock NPC. Use a custom packet carrying a string argument. Zone 101 entry 11011 is the reference line. |
| .76 (0x95/0x96) | No stock NPC. Use GM Home entry 7492 through a custom event. |
| .77 (0xA4..0xAC) | AB/AC: Zebada in Uleguerand Range, event 15. A4..A8: none. |
| .78 (0xB4) | Basic message 129 or 565 by custom packet. Mog Garden 7592 has no trigger. |
| .79 (0x80) | `!additem` then read `Obtained: <item>.`. Mode 2 has none. |
