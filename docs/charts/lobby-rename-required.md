# Lobby: rename-required character

Read statically from the pinned game, build 2026-11-02. No client ran. Addresses are `FFXiMain.dll`.
Main function: the character select loop `10244c00`. Request runner: `1023cb60`. Error box: `1023fab0` with `1023d440`.
An error box for code N prints `FFXI-` plus 3000 + N (`1023d440`).

## Rename-required name entry submit

Question: which local rules reject a name, what code 313 does, and what follows an accepted name.

### Entry

- The character list copies the lobby `renamef` bit (entry byte +0x0A, bit 0) into each slot (`1023f1c0`, `100ef950`).
- Selecting a slot with that bit shows one message box, lobby string (category 8, id 0xDA), then opens name entry.
- The name field starts empty and takes at most 15 characters (`102396d0`, `101c71b0`).
- A generated name is offered for the slot's race and sex (`10239b10`). Accept only submits; it checks nothing.
- Cancel returns to the character list.
- After a submitted name a confirm box opens (`1023f980`, mode 5). Choice 1 reopens name entry.
- The box comes before both local rules below.

### Confirm box

- It is the Yes and No window `ptc6yesn`, which the login and register questions use (draw `1023dd60`).
- Its lines are lobby strings (8, 0xAF), with the typed name, and (8, 0xB0): the register question of creation.
- `1023f980` starts its answer at 1, which is No. The register question's recorded cursor is on No.
- Answer 0 (Yes) continues. Answer 1 (No) reopens name entry.
- Escape does nothing: the window's cancel message acts only on its other box types (`1023e660`).
- Inference: the warning mark of the register and login boxes shows here too. No rename frame shows this box.

### Local rules before the send

1. A name shorter than 3 characters opens box `FFXI-3110`, then the character list returns. Nothing is sent.
2. A name equal (case-sensitive) to the last name the server refused opens the stored code's box again. Nothing is sent.

No other length, letter or case test is in the submit path. The refused name is kept for this character select visit.

### Send and replies

- The client writes the new name into the slot. Stage 0x16 (`100eecb0`) sends lobby command 0x28 (`10115d80`, builder `10116760`).
  It is 0x44 bytes. Offset 0x1C holds the slot's content id, 0x24 the name.
- On code 313 (also 322), one box `FFXI-3313` opens. No second box follows.
- The client restores the old name in the slot and remembers the refused name and code.
- OK returns to the character list, not to name entry. Selecting the slot again repeats the entry from the start.
- Code 331 (0x14B) or a cancelled wait leaves character select instead.
- Any other error code at this step also restores the old name, shows one box and returns to the character list.
  Code 305 at this step therefore shows `FFXI-3305` alone.

### Accepted name

The runner continues to stage 0x13, the content ID list reload, and stage 2, a character list request (command 0x1F).
`docs/charts/lobby-content-list-reload.md` gives both stages. The slot keeps the new name, which was written before the send.

## Lobby server failure during the rename step

Question: what code 305 shows, whether `FFXI-3115` follows, and the screen after OK.

The rename run has three stages: 0x16 (rename request), 0x13 (content ID list) and 2 (character list).
The result depends on the stage that reports the error (`1023cb60`).

| Failing stage | Boxes | After OK |
| --- | --- | --- |
| 0x16, the rename request | `FFXI-3305` | character list; old name restored |
| 0x13 or 2, after the name was accepted | `FFXI-3305`, then `FFXI-3115` | character select exits (result -2) |

For the second row the client also restores the old slot name before it exits.
A repeated name after a 305 is sent again; only codes 313 and 322 are remembered.

## Unknowns

- Character set and case filtering inside the system text field (input type 2) was not traced.
- The text the error box prints besides the number.
- Whether No reopens name entry with the typed name. Kuluu reopens it empty.
- Lobby DAT `ROM/165/70.DAT` holds "unavailable" and "Unable to connect to world server" texts. Their use by these boxes was not followed.
- Which screen follows the -2 exit from character select.
- The bytes after offset 0x34 in command 0x28. Offset 0x20 holds a u16 from the roster entry.
- The box rules assume the server answers with a lobby error reply (command 4).
