# Level Sync, alliance leader and Dissolve (2026-12-22)

Beads `kuluu-next-f6s0.26.1`, `.26.2`, `.26.6`.

## Reference identity

Pinned xi-on-anything reference, baseline profile, 1280x720, shared trial server, Northern San d'Oria.
Characters Surveyfivr (reference), Surveyfivn, Surveyfour and Surveyfoun (headless partners).
Frames: `artifacts/implement-1462-w76/ref*.png`. Older frames: `artifacts/parity-survey-61fc/w6/`.

## Level Sync window

- Party Leader > Level Sync opens the Member List rows in a window titled `Level Sync`.
  Help: `Please select the player to whom you would like to synchronize your level.` (w6).
- A member with `/anon` shows empty brackets and Enter does nothing (w6).
- Rows pad levels to two digits; a missing support job is five blanks. A ten-letter name draws whole.
- Enter on a named row asks `Synchronize your level with that of <name>?`, Yes/No, cursor on No.
  The window stays drawn; the help line is empty while the question shows.
- After Yes the window closes and the Party rows stay. The last row reads `Lvl. Sync Off`.
  Help: `Remove your level synchronization.`
- `Lvl. Sync Off` asks `Remove your level synchronization with <name>?`, cursor on No, with no window.

## Markers

- Synced members' plates show the Level Sync icon (`fontshp` code 0xA8) in place of the New Adventurer mark.
- The Equipment status block draws the restricted main job line in blue (w6). The support job line stays white.
  Kuluu already draws the main job line blue; the unsynced reference colour of that block is unobserved.
- The server sets the icon bit (0x04) of s2c 0x067 type 2 body 0x0C for a synced actor.

## c2s bytes (packet tap, header sequence omitted)

| Action | Id | Body |
|---|---|---|
| Sync Yes | 0x077 | name[16], kind 0, change 6, 00 00 |
| Sync off Yes | 0x077 | designee name[16], kind 0, change 7, 00 00 |
| `/acmd leader surveyfour` | 0x077 | `Surveyfour` padded to 16, kind 5, change 1, 00 00 |
| `/acmd kick surveyfour` | 0x071 | six zeros, kind 5, 00, name[16] |
| `/acmd leave` | 0x06F | 05 00 00 00 |
| Alliance > Dissolve | 0x070 | 05 00 00 00 |

Dissolve returned to the Party rows. `/acmd breakup` typed by a party leader that was no longer
alliance leader sent nothing; its alliance-leader case was not captured, so Kuluu does not send it.
