# Light Shot weapon swap

Static chart, game 30261102_0 (`build/reference-november` translation and that game's DAT files). No trial.

## Light Shot gun and melee weapon timing

Question: which commands of the Light Shot routine show the gun, remove it and return the melee weapon, and at which tick?
Does the time come from the routine alone, or does it wait for the body clip, whose length can depend on the race?

File. The s2c 0x028 job ability result (category 6) starts routine `main` of file 0x113C plus the animation id.
Light Shot sends animation 123, so the file id is 4535 (`ROM/164/62.DAT`). The file id has no race term.

Tick 0 is the start of `main`. A command's delay is waited after the command runs. `main` holds these, in ticks of 1/60 s:

| Tick | Command | Visible result |
| --- | --- | --- |
| 0 | two 0x75 hide commands, weapon slots 1 and 0 | main and sub weapons disappear; only for an engaged actor |
| 0 | 0x75 hide command, slot 2, duration 15 | the ranged weapon stays hidden |
| 15 | end of that duration | the gun appears |
| 0 | 0x59, duration 184 | holds off the actor's idle and weapon update |
| 0 | 0x2E, duration 184 | counts up a second actor lock; its end forces no refresh for the plain engaged idle |
| 0, 80, 100 | 0x05 body motions `gu0`, `gu1`, `gu2`, durations 80, 20, 84 | the shot animation |
| 184 | 0x75 hide command, slot 2 | the gun disappears |
| 214 | end of `main` | none |

Rules:

- The gun shows from tick 15 to tick 184 (about 2.8 s). Both changes are instant part visibility switches.
- `main` has no command that scales the weapon model.
  Its sub-routines `card`, `cas0` and `ht00` hold no weapon command.
- Both gun times come from the routine alone. No command waits for a body clip to end, so they do not depend on race.
- `main` never shows the melee weapons again. The actor's own update restores the engaged weapon set: main and sub shown,
  ranged hidden. Command 0x59 blocks that update until tick 184, so the melee weapons cannot return earlier.
- One result target runs the `0x31` to `0x32` block once.

Inputs: actor status (engaged or not) and the animation id in the result.

Read:

- Packet 0x028 handler 0x1009e400; job ability goes to actor vtable slot 0x2C0, 0x100a9230.
- File base by category: 0x100a8cf0 (table 0x100a8d2c).
- Routine tick 0x10057e10; interpreter 0x10057fb0, jump table 0x1005dc1c: 0x75 at 0x1005be14, 0x59 at 0x1005c907,
  0x2E at 0x1005c86d, 0x32 at 0x1005d8dd.
- 0x75: hide 0x100d60e0, show 0x100d5f10, part flag 0x1002b430. Timed form 0x10061960, ended by 0x10061920.
- 0x59 lock: 0x10062650 and 0x10062600, actor counter +0x80 (0x100832d0, 0x100832e0).
- Actor update 0x100c83c0: skips while +0x80 is set; engaged default weapon set at 0x100c87c7.
- 0x2E end: 0x100622c0, then 0x100ca9b0.

Unknowns:

- The tick at which the melee weapons return. After tick 184 the update returns early while the wanted idle name and speed
  match the stored ones. No writer that resets the stored name at the end of this routine was found. So the empty-hands
  time, and whether it follows the end of `gu2` for each race, is not established.
- A recorded trial (`docs/combat-weapon-hide-paired-observations-20261203.json`) saw the swords return about 3.5 s after
  they disappeared, so near tick 212. This chart did not derive that time.
- Lengths of the `gu0`, `gu1` and `gu2` clips for Hume male and Mithra, and what a clip end does to the pose.
- What draws a visible shrink of the gun. The Bead `kuluu-next-dwfc.4.40` records scale keys on a joint of the Hume male
  `gu2` clip. This chart did not read the clips. If the clip does it, the visible shrink time can differ by race,
  while the two part switches above do not.
- That slots 0, 1 and 2 are main, sub and ranged. The default engaged set supports it.
- The routine time scale is taken as 1. The timed hide ends on the first frame below zero, so near tick 16.

Later static read (implement-2d89-w184, 2026-12-29): the `gu21` scale keys do differ by race.
Hume male joint 89 reaches zero at key 33 and Mithra joint 89 at key 22.
See `docs/light-shot-gu21-scale-keys-static-implement-2d89-w184-20261229.json`.

## A melee swing during Light Shot

Question: a swing starts while the routine hides main and sub. What shows them again?

Static read, same game. Observed once: Bead `kuluu-next-dwfc.4.50`, another player's character in the reference.

- No swing routine (`ati?`, `bti?`) holds a 0x75 or 0xA3 command. The actor update is held off by the 0x59 lock.
- 1752 of 1878 `atk0` voice routines call `hwat`. A sample holds `hwat`, voice `vatk`, command 0x24, command 0x32.
- `hwat` (`ROM/0/0.DAT`) holds three 0x75 commands: show slot 0, show slot 1, hide slot 2.
- 0x24 selects the swing routine of the current result and starts it with an end lead of 10 frames.
- 0x32 with no 0x31 before it advances to the next result and restarts `atk0` at its first command.

Rules:

- Each swing of a round starts with `hwat`, so main and sub show from the first frame of every swing.
- The rule reads the attacking actor only. It does not test for the client's own player.
- A later command wins. The end of the tick 0 to 15 ranged hide still shows the gun after `hwat` hid it.
- A swing that starts after tick 15 hides the gun. No trial has filmed this case.
- A command writes its slot once. A routine that ends does not restore an earlier command of another routine.

Read: 0x24 at 0x1005a95e (swing choice 0x100d6850, lead 0x1005e540), 0x32 at 0x1005d8dd (next result 0x1018e3e0, 0x1018dff0).

Unknown: the command that holds `atk0` until the next swing is due is taken to be 0x24. Its wait path was not read.

