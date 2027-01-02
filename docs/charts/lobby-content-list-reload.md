# Lobby: PlayOnline content ID list reload

Read statically from the pinned game, build 2026-11-02 (reference pin `4cb22de1`). No client ran.
Addresses are `FFXiMain.dll`. The function `1023b530` runs the network stages of one operation.

## Reload after a roster operation

Question: which lobby operations make the game reload the content ID list, and when.

### Operations and stages

The runner takes an operation number and runs network stages in order (dispatcher `100da760`).

| Operation | What the player did | Stages | Content ID list reload |
| --- | --- | --- | --- |
| 1 | play the selected character | 3 (command 0x07) | no |
| 2 | delete a character | 5 (command 0x14), 19, 2 | yes |
| 3 | register a new character | 20 (0x22, skipped on a condition), 4 (0x21), 19, 2 | yes |
| 4 | check a new name | 20 (0x22) | no |
| 5 | rename a flagged character | 22 (command 0x28), 19, 2 | yes |
| 6 | world transfer | 23 (command 0x2B), 19, 2, 3 | yes |

- Stage 19 (`100ee0b0`) is the reload: gamecore slots 175 and 176, PlayOnline `cmd 1 sub 3` with no body.
- Stage 2 (`100edfb0`) requests the character list (command 0x1F, builder `10115610`).
- The operation is the fourth argument of `1023b530`. Its third argument also adds stage 19 before an operation.
  Every direct caller passes 0 there.

### Timing

- The reload starts after the reply to the operation's own command is accepted.
- The character list request follows the end of the reload.
- A failed command stage ends the operation. No reload goes out.
- A failed reload also ends the operation, with the lost connection box `FFXI-3115`.

World transfer has no trigger in this build (`docs/lobby-provider.md`, 0x2B world pick).
Race change is not a lobby operation. The roster only draws its mark.

### Unknowns

- No trial recorded the reload after a delete, a rename or a transfer.
  Registration is observed (`docs/playonline-message-rows-implement-ae58-w19-20270102.md`).
- The condition that skips stage 20 in operation 3 was not followed.

## List request after an accepted rename

Question: what the game sends between the accepted 0x28 and the login.

- Operation 5 runs stage 19 and then stage 2, a character list request (command 0x1F).
- A failure in either stage restores the old name in the slot, shows the error and `FFXI-3115`, and leaves character select.
  `docs/charts/lobby-rename-required.md#lobby-server-failure-during-the-rename-step` gives the boxes.

Unknowns: no trial recorded the request, and whether the new list replaces the slot rows was not followed.

## Refused delete

Question: what the player sees when the server answers command 0x14 with a lobby error.

- A lobby error reply (result 0x04, code at +0x20) fails stage 5 (`100ef020`).
- The runner shows one box, `FFXI-` plus 3000 + code (`1023bae6`). `FFXI-3115` does not follow.
- The delete flow (`1023b210`, branch `1023b48e`) skips the removal. OK returns to the character list with the character in it.
- No content ID list reload and no list request go out.
- Code 331 leaves character select instead. No other code is special.
- LandSandBoat refuses with code 332 when `login.CHARACTER_DELETION` is false, so the box is `FFXI-3332`.

Unknowns: no trial showed a refused delete. The frame behind the box was not read.
