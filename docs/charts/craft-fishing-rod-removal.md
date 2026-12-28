# Fishing rod removal charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000) and its DAT files.

## Fishing rod removal after release

Scenario: `Fishing rod removal time after release at a frame interval of 0.05 s or less`.

### Question

After the player gives up (Escape while waiting), what removes the rod model, and when?
Which clip and routine play, and do catch, rod break and line break use the same rule?

### Rule

- The rod is its own actor, linked to the character. The client destroys it when the applied animation status is no longer a fishing status.
- No routine stage and no timer removes it. The trigger is the server's next non-fishing status, normally 0. The removal is immediate, with no fade.
- Give up while waiting: Escape sends c2s `0x110` mode 3 with value 201. The client does not change its own status.
  An Escape in the first 3 s of waiting is kept and sent when those 3 s end.
- The server's status 62 plays routine `fsh6` on the character and on the rod. It first stops `fsh0` to `fsh9`.
- The character `fsh6` is motion `fh9?` for 40/60 s, then `fh4?` for 124/60 s. The total is 164/60 = 2.73 s.
- `fsh6` also holds the character's status for 164/60 s (stage `0x1F`). A new status is not applied while the hold runs.
- The client sends `0x110` mode 4 (release) only when none of `fsh2` to `fsh6` runs on the character.
  It also needs 1 s since its last `0x110`. It tries again each frame until both are true.
- The server answers mode 4 with status 0. The client applies it and destroys the rod.
- So the rod stays for the whole give-up clip. It goes one server round trip after the clip ends.
  The time from the status 62 arrival is 2.73 s plus that round trip.
- The same rule covers every result. Only the status, routine and clip length change:

| Result | Status | Routine | Length in 1/60 s |
|---|---|---|---|
| catch | 58 | `fsh2` | 292 (4.87 s) |
| rod break | 59 | `fsh3` | 248 (4.13 s) |
| line break | 60 | `fsh4` | 248 (4.13 s) |
| monster catch | 61 | `fsh5` | 198 (3.30 s) |
| give up, lost, nothing | 62 | `fsh6` | 164 (2.73 s) |

- The lengths are the same in the character fishing files of all races that were read.
- Rod index 12 loads another character file. Its routines have no hold. Its `fsh6` is one 80/60 s motion, and `fsh2` to `fsh5` run 240 to 290.
- A give up with a fish on the line sends value 200. The same release rule then applies.
- A status that ends fishing outside a result clip removes the rod at once, for example when waiting is interrupted.
- Frame interval: the routine lengths are in game time and the 1 s send limit is in clock time. Neither is a frame count.
  At 0.05 s or less per frame, the expected error from frame steps is a few frames.
- If status 62 arrives more than 1 s after mode 3, the client can send mode 4 before it sees status 62.
  Then status 0 removes the rod and the clip is cut or does not play.
- Another player's rod follows the same character-side rule. The viewer sends nothing for it.

### Inputs

- The animation status from the server (38 to 43 and 50 are the old fishing set, 56 to 62 the current one).
- The result routine of the character fishing file, and its hold stage.
- The per-packet-id send limit, 1000 ms by default.
- The rod index, entity field `+0x10C` (low 12 bits).

### Where it was read

- Current fishing state machine `f_10089100`: Escape `0x10089289` and `f_10088b20`, release wait `0x1008953a`. Old set: `f_100883e0`.
- Send `f_10088380`, send limit `f_100fc510`, default interval set in `f_100f9a80`.
- Status apply `f_1008e9a0`, hold test `f_1008b460` with `f_10083320`. Routine per status `f_1008c6c0`, name table `0x1032e498`.
- Hold stage `0x1F`: task `f_100601f0`, destructor `f_100602d0`, counter `f_100a4140` and `f_100a4160` (entity `+0x11C`).
- Stop routine `f_10056ef0`, routine running test `f_10057010`.
- Rod actor create in `f_1008f740` at `0x10090d4a` (entity `+0xA4`), destroy `f_10092870`, called at `0x100916a9`.
- Per-frame entity pass `f_10095900`.
- File tables: rod actor `0x10360598` (by race, plus the rod index), character fishing motions `0x103605ac` (`f_100d2a10`).
  Hume male: character file 38604 (`ROM/90/15.DAT`), rod files from 39307. Rod index 12: character file 38605 (`ROM/143/47.DAT`).

### Unknowns

- The server's tick delay between mode 4 and status 0, and what a retail server sends. The LSB server sends status 0.
- Whether any code outside the read paths changes the `0x110` send interval from 1000 ms.
- How long the queued packet waits before it leaves the client.
- Whether the routine clock truncates or clamps a frame step. So the sub-frame timing is not settled.
- Where the server sets the rod index, and which rod item has index 12.
- The own-player status override (entity `+0x174`) was not followed.
- Whether the rod motion shows anything that hides the rod before it is destroyed. No visibility stage is in the rod routines read.
