# Fishing rod removal charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000) and its DAT files.

## Fishing rod removal after release

Scenario: `Fishing rod removal time after release at a frame interval of 0.05 s or less`.

### Question

After the player gives up (Escape while waiting), what removes the rod model, and when?
Which clip and routine play, and do catch, rod break and line break use the same rule?

### Rule

Two separate things happen. The player sees the first.

**The model disappears by the rod's own motion.**

- The rod is its own actor, with its own model, motions and routines.
- A result status plays one routine on the character and on the rod. The rod's last motion scales the rod root to zero.
- That motion is `fh4?` (catch, line break, monster, give up) or `fha?` (rod break). The rod idle motion `idl0` also holds the root at zero.
- So no routine command, packet or timer hides the rod. It shrinks away at a fixed point of the result clip.
- Give up is status 62, routine `fsh6`: rod motion `fh9?` for 40/60 s, then `fh4?`. The root reaches zero at one `fh4?` key:

| Race (rod file base) | Root bone | Zero key | Time after `fsh6` starts, at 4/60 s per key |
|---|---|---|---|
| Hume M (39307) | 2 | 25 | 140/60 = 2.33 s |
| Hume F (39339) | 1 | 29 | 156/60 = 2.60 s |
| Elvaan M (39371) | 2 | 26 | 144/60 = 2.40 s |
| Elvaan F (39403) | 1 | 23 | 132/60 = 2.20 s |
| Tarutaru (39435) | 2 | 23 | 132/60 = 2.20 s |
| Mithra (39467) | 1 | 24 | 136/60 = 2.27 s |
| Galka (39499) | 1 | 25 | 140/60 = 2.33 s |

- The keys are the same for rod indices 0 to 15, except 12, which has other files.
- The root shrinks over a few keys before the zero key, so the rod gets small before it is gone.
- `fsh6` itself runs 164/60 = 2.73 s. The rod is gone before the clip ends.
- The same rule covers each result. Only the clip changes:

| Result | Status | Routine | Rod motion that removes it starts at | Routine length |
|---|---|---|---|---|
| catch | 58 | `fsh2` | 168/60 s | 292 (4.87 s) |
| rod break | 59 | `fsh3` | 124/60 s (`fha?`) | 248 (4.13 s) |
| line break | 60 | `fsh4` | 124/60 s | 248 (4.13 s) |
| monster catch | 61 | `fsh5` | 136/60 s, a 62/60 s stage | 198 (3.30 s) |
| give up, lost, nothing | 62 | `fsh6` | 40/60 s | 164 (2.73 s) |

- The removal time is the start above plus the zero key. It was not computed for `fsh5`, whose stage is half as long.
- On a rod break the first rod motion `fh5?` also hides some bones other than the root.
- Frame interval: the motion runs in game time. At 0.05 s or less per frame, the removal is seen on the next frame.

**The rod actor is destroyed later.**

- The client destroys it when the applied animation status is no longer a fishing status. No fade, no routine stage, no timer.
- Give up while waiting: Escape sends c2s `0x110` mode 3 with value 201. The client does not change its own status.
- Escape is not read in the first 3 s of waiting, and is not kept. Enter is kept and sends the same request when the 3 s end.
- The server's status 62 starts `fsh6`. It first stops `fsh0` to `fsh9`.
- The character `fsh6` also holds the character's status for 164/60 s (stage `0x1F`). A new status is not applied while the hold runs.
- The client sends mode 4 (release) only when none of `fsh2` to `fsh6` runs on the character.
  It also needs 1 s since its last `0x110`. It tries again each frame until both are true.
- The server answers mode 4 with status 0. The actor goes one server round trip after the clip ends, already invisible.
- A status that ends fishing outside a result clip destroys the actor at once, so a visible rod goes then.
- If status 62 arrives more than 1 s after mode 3, the client can send mode 4 before it sees status 62.
  Then status 0 removes the rod and the clip is cut or does not play.
- A give up with a fish on the line sends value 200. The same rules then apply.
- Rod index 12 loads another character file, with no hold. Its `fsh6` is one 80/60 s motion. Its rod removal was not read.
- Another player's rod follows the same rules. The viewer sends nothing for it.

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
- Rod motions: chunk type `0x2B` of each rod file, scale tracks. Stage lists: chunk type `0x07`. Hume male rod 0 is `ROM/90/58.DAT`.
- Rod actor create in `f_1008f740` at `0x10090d4a` (entity `+0xA4`), destroy `f_10092870`, called at `0x100916a9`.
- Per-frame entity pass `f_10095900`.
- File tables: rod actor `0x10360598` (by race, plus the rod index), character fishing motions `0x103605ac` (`f_100d2a10`).
  Hume male: character file 38604 (`ROM/90/15.DAT`). Rod index 12: character file 38605 (`ROM/143/47.DAT`).

### Unknowns

- The server's tick delay between mode 4 and status 0, and what a retail server sends. The LSB server sends status 0.
- Whether any code outside the read paths changes the `0x110` send interval from 1000 ms.
- How long the queued packet waits before it leaves the client.
- Whether the routine clock truncates or clamps a frame step. So the sub-frame timing is not settled.
- Where the server sets the rod index, and which rod item has index 12.
- The own-player status override (entity `+0x174`) was not followed.
- How a motion key maps to time. 4/60 s per key follows the motion speed 0.5; the stage-to-rate code was not followed.
  A stretch to the stage length would move a time by up to about 0.1 s.
- Whether the client interpolates between keys, so when the shrinking rod stops being visible.
- Whether the half-length `fsh5` stage compresses its motion. If not, its zero key falls after the routine ends.
- What makes bone 1 or 2 the drawn root was not read from the skeleton; the idle motion's zero scale supports it.
