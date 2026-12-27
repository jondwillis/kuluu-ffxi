# Link List member name colour chart

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000, install `build/game-installs/30261102_0`).
Server field meanings are from `build/lsb-server/src/search`.

## Name colour in the linkshell member list

### Question

Which value selects the colour of a member's name in the Link List: rank, zone, same party, or the linkshell colour?
Which colour does each value give, and which fields of the server's list entry supply it?

### Rule

Two bits of the entry's flags select the name colour. The first match wins:

| Order | Condition | LSB meaning | `ncol` entry | DAT bytes (0x80 = unity) |
|---|---|---|---|---|
| 1 | flags bit 0x0008 | member leads its party | 5 | `7f 7f 60 7f` (pale yellow) |
| 2 | flags bit 0x2000 | member is in a party, any party | 1 | `60 7f 7f 7f` (light cyan) |
| 3 | neither | not in a party | none | `80 80 80 80` (unmodified) |

- Rank does not colour the name. It selects a neutral-tinted icon in the first column.
- Zone does not colour the name. The zone name column is left empty when the member is in the viewer's zone.
- The viewer's own party does not matter. No party member list is consulted.
- The linkshell's own colour is not used in this list.
- Mentor (0x0001), disconnecting (0x0800), away and anonymous bits do not change the name colour.
- The entry carries no alliance bit that the name colour reads. An alliance member is cyan or yellow by the same two bits.

Rank icon, from the rank byte of the listed linkshell:

| Rank byte | LSB meaning | Icon id |
|---|---|---|
| 1 (also 0 and above 3) | holder (shell) | 0x201 |
| 2 | sack | 0x202 |
| 3 | pearl | 0x203 |

The list has three rank bytes and three linkshell ids. The client picks the rank at the position of the id
that equals the viewer's linkshell for the listed slot. An entry with no matching id gets no row.

### Inputs

Search server entry fields (`CLinkshellListPacket::AddPlayer`), as the client parser stores them:

- `Flags1` (type 0x06, 16 bits) is the low half of the flags word. It holds both colour bits.
- `Flags2` (type 0x16, 32 bits) supplies only the high half. Its low 16 bits are replaced by `Flags1`.
- `LinkshellRank` (type 0x0D): three 8-bit ranks, then three 32-bit linkshell ids.
- `Area` (type 0x01): zone id for the zone column. `Name` (type 0x00): the text.

### Where read

- `0x101e7220`: the Link List request. It calls `0x1020bfe0` with mode 3 and linkshell slot 1 or 2.
- Window class vtable `0x1033a7e0`: open `0x101e6560` (menus `link6`, `link12`), row builder `0x101e6420`.
- `0x101e6420`: columns are rank icon (type 0x15), comment icon, status icons (0x10), name (0x29), zone (0x23).
  Jump table `0x101e6550` maps the rank. `0x101e6270` and `0x101e62b0` match the linkshell id.
- `0x101f6180`, type 0x29 (`0x101f702b`): the two flag tests and the colours at `0x104e2d64` and `0x104e2d54`.
- `0x1011dd40`: loads 23 colours from menu resource `menu    ncol    ` into `0x104e2d50`.
  The bytes were read from `ROM/0/0.DAT`; `ROM/0/1.DAT` holds the same 23 values.
- `0x100e2060` (response handler) and `0x10106320` (entry parser): field offsets and the flags merge.
- `0x101e6420` is not the `/sea` result builder. That one is `0x1020bd50`, in another window class.

### Recorded trial

`docs/two-player-paired-observations-survey-b64a-w52-20261227.json` (`link_list_name_colour`) was read after the first commit.
It recorded white, cyan and yellow for the three states, which agrees with the rule and the R, G, B, A byte order.

### Unknowns

- Which members the server marks with 0x0008 in an alliance is a server matter. LSB compares the party id with the member id.
- Which menu row or command calls `0x101e7220` was not followed.
- What the status icons and the comment icon show for each bit was not followed.
