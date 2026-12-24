# Title Config: Title Music and volume in the reference (2026-12-24)

Bead: kuluu-next-f6s0.32.1.5. Observed on the laptop, lobby only.

## Identity and method

- Reference: pin `4cb22de1`, clone `/Volumes/Kuluu/src/xi-ref-audio` with `silent-sound-diagnostics.patch` and
  `silent-sound-volume-log.patch`, game `30261102_0`, baseline profile.
- Launch: `FFXI_SOUND_LOG=1 scripts/run-reference.py --reference-root <clone> --silent-audio --timing`.
- Probe: the `[sound]` lines. They name each `.bgw` open and each buffer `play`, `stop` and `volume` in
  hundredths of a decibel.
- Evidence: `artifacts/implement-084c-w149/` (`ref1.log`, `ref2.log`, `config0.png`, `sel0.png` to `sel7.png`,
  `vol-*.png`, `reopen.png`, `roster.png`).

## Title Music

The row has eight icons. Left and Right move a cursor over them and change no sound. Confirm selects the icon
under the cursor, and a red underline marks the selection. The help line follows the cursor.

| Choice | Help entry names | File |
| --- | --- | --- |
| 0 (note icon, default) | the newest version's song | `music034.bgw` |
| 1 | Vana'diel March | `music108.bgw` |
| 2 | Unity | `music242.bgw` |
| 3 | Vana'diel March #4 | `music179.bgw` |
| 4 | Wings of the Goddess | `music140.bgw` |
| 5 | A New Direction | `music058.bgw` |
| 6 | We Are Vana'diel | `music034.bgw` |
| 7 (`?`) | random | `music140.bgw` in one draw |

- A selection takes effect with the window still open. The old track fades for about 2.5 s, then the new one starts.
- The title track keeps playing in the character list.
- Choice 2 looped past its 92.6 s length for 223 s with no change.
- Choice 0 changed by itself in both launches. `music034.bgw` played about 138 s, faded out over 6.3 s,
  and `music108.bgw` started about 145 s after the first start. It then played for over 290 s with no further change.
- The window reopens with the cursor on the first row and on icon 0, whatever the selection is.

## Title Music and Sound Effects Volume

- Left and Right do nothing on the row until Confirm enters the slider.
- Inside the slider, each Left or Right press moves 1 percent. The range is 0 to 100. Up and Down do nothing.
- Confirm or Escape leaves the slider. Escape there does not close the window.
- Each press changes the level at once, for the music and for menu sounds.
- Menu cue, centred: -298 at 100 percent and -994 at 50 percent. These are the effects-volume curve at
  indexes 127 and 63, so the level is `trunc(127 * percent / 100)`.
- `music034.bgw`: -398 at 100 percent. `music108.bgw`: -538 at 100 percent; -4595, -4200 and -3919 at 1, 2 and
  3 percent; -10000 at 0 percent. The same index on the same curve, times a per-track factor, gives these values.
- Help line: `Adjust the volume of the title screen music and sound effects.`

## Persistence

- Both values held across closing and reopening the window.
- Across a relaunch: not observed. The host saves registry changes only to a `--reg-overlay` file, and
  `run-reference.py` passes none. A new launch starts at choice 0 and full volume.

## Needs observation

- What anchors the 138 s change of choice 0, whether it repeats, and whether choices 6 and 7 do the same.
- Whether the random choice draws again on a later visit, and its pool.
- Music on the create and delete screens.
- Which sound effect ids the lobby cursor, confirm and cancel play.
- Cursor behavior on the Logout Destination and Background Aspect Ratio rows, and the aspect step.
