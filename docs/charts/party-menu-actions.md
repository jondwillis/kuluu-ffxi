# Party menu actions: dissolve, leader and member picks, Autogroup

Read from the baseline game, build 2026-11-02. No client or server ran.

The six party command windows are built by `0x10202DB0`. Each has a handler that switches on the row id.
Which DAT menu name opens each window was not read. A window is identified here by its rows and their senders.

## Alliance Dissolve

Question: what happens after Enter on Dissolve in the Alliance submenu?

### Rule

1. The Alliance submenu has two rows. Row id 1 sends an alliance invite. Row id 2 is Dissolve.
2. Enter on Dissolve asks no confirmation.
3. The client sends c2s `0x070` (size 6) with `Kind` = 5 at offset 4.
4. It sends only when the own party flags hold the alliance leader bit (`0x08`). Otherwise it sends nothing and prints nothing.
5. In both cases it then closes the Alliance submenu (`menu    prty4`).
6. The client prints no chat line.

`/acmd breakup` uses the same sender. The party form of the same sender (`Kind` 0) needs the party leader bit (`0x04`).

### Server answer

LSB checks the alliance leader and dissolves the alliance. Each party then gets a new group table and list.
The s2c group handlers `0x100EA4D0` and `0x100EA6B0` call no print function.

### Read at

- Submenu handler `0x10207890`; sender call `0x10206880`; sender `0x100E91D0`.
- The row that opens the submenu: row id 7 of handler `0x102074E0`.
- LSB `0x070_group_breakup.cpp`.

### Unknowns

- The row labels and whether a row is greyed for a player who is not the alliance leader.
- Lines that either side prints from another packet handler after the server answer.

## Change leader and remove member

Question: how is the member picked for Chg. Leader and Rmv. Member, and what follows?

### Rule

1. Enter on the row (row id 4 leader, row id 5 remove) opens a member pick on the party list. It asks no confirmation first.
2. The list holds the own party only, at most six rows.
3. The cursor starts on the current target when the target is a party member. Otherwise it starts on the first row.
4. Enter on a member calls the sender at once. No confirmation follows. The own row is accepted.
5. Chg. Leader sends for any row, the own row too. Rmv. Member sends nothing for the own row.
6. The pick then closes. Chg. Leader also closes the command window that held the row. Rmv. Member keeps it open.
7. Cancel closes the pick, sends nothing, and keeps the command window.
8. The client prints no chat line.

Change leader sends c2s `0x077` (size `0x16`):

| Offset | Value |
| --- | --- |
| 4 | member name, at most 15 characters |
| `0x14` | `Kind` = 0 (party) |
| `0x15` | `ChangeKind` = 0 (set party leader) |

Remove member sends c2s `0x071` (size `0x1C`):

| Offset | Value |
| --- | --- |
| 4 | `UniqueNo` = 0 |
| 8 | `ActIndex` = 0 |
| `0x0A` | `Kind` = 0 (party) |
| `0x0C` | member name, at most 15 characters |

The client does not test for party leader before either send. `/pcmd leader` and `/pcmd kick` use the same senders.

### Server answer

LSB accepts both only from the party leader, and not during an event.
For a new leader it reloads the party. For a removal, the removed player gets an empty group table and a new list.
It sends no chat message for either, apart from Level Sync messages.

### Read at

- Handlers `0x102074E0` and `0x10207720`, row ids 4 and 5.
- Pick starts `0x10206650` and `0x102065F0`; pick setup `0x10204390`; keys `0x10204D00`; confirm `0x102045F0`; close `0x10204510`.
- Callbacks `0x10206630` and `0x102065B0`; senders `0x100E9560` and `0x100E9360`.
- LSB `0x071_group_strike.cpp`, `0x077_group_change2.cpp`, `party.cpp`.

### Unknowns

- The row labels, help text, and whether a row is greyed or absent for a player who is not the leader.
- Whether the command window also closes or dims when the server changes the own party role (per-frame `0x10206CD0`).
- Lines that either side prints from another packet handler after the server answer.

## Autogroup when solo

Question: what does Enter on Autogroup do for a solo player?

### Rule

1. The solo command window has seven rows. Row id 5 is Autogroup.
2. The row has two labels: menu string entry 389 while the flag is clear, entry 390 while it is set.
3. The window refreshes the label each frame from the client's copy of the server config flags.
4. Turning it on with stored join requests first asks "Really reset request history?" (message table 9, entry `0x140`).
   On yes, the client clears the history and prints "All requests to join have been deleted." (entry `0x142`).
   With either answer, it then sends the toggle.
5. Otherwise Enter sends the toggle at once, with no confirmation and no chat line.
6. The toggle is c2s `0x0DC` (size `0x14`): offsets 4 to `0x0F` are zero except offset 7 = `0x20` (auto party).
   Offset `0x10` = 1 to set, or 2 to clear.
7. The client does not change its own flag. The label changes when s2c `0x0B4` brings the new flags.
8. The handler closes no menu.

### Server answer

LSB stores the flag and sends s2c `0x0B4` and a character status update. It sends no chat message for this flag.

### Read at

- Window vtable `0x1033C040`: handler `0x10206FB0`, refresh `0x10206EA0`, per-frame update `0x10206CD0`.
- Toggle `0x102064F0`; dialog callback `0x10206550`; history clear `0x1020D9F0`; sender `0x10206260` and `0x100E4710`.
- Flag read `0x100E4830` (case 11); s2c config copy `0x100E4F90`.
- Message text: file id `0xD960` (`ROM/165/72.DAT`), entries 320 and 322.
- LSB `0x0dc_config.cpp`.

### Unknowns

- The text of the two row labels.
- What the stored request history holds beyond the entries that `0x100A2610` adds, and the dialog's default row.
- That the dialog runs the callback on No, which the "either answer" rule needs, and what Escape does.
- Which name flag or icon other players and the own client show for the auto party state.
