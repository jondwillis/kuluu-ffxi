# Download bar after a same-zone zone change (kuluu-next-01za0, 2026-12-24)

## Identities and inputs

- Reference: `build/reference-november` baseline, `--timing`, game 30261102_0, account `sv8ref1128` (Lobbyrone).
- Kuluu: commit 6cb48d56d (without fix d72dcae50), baseline, `--timing`, account `sv8nat1128` (Lobbykone).
- Server: shared xi-trial, laptop. Both clients got the same GM line at the same time.
- Test spot: West Ronfaure (100), `!pos 147 -49.7 116`. No NPC or mob was in Kuluu's entity list there (only the two characters).
- Frames and logs: `artifacts/implement-084c-w142/<case>/`. `strips.png` holds the top row of each frame.
  Sampler: `artifacts/implement-084c-w142/sample.py`. Reference frames come from the control port `capture`, Kuluu frames from key-drive screenshots.
- Times are seconds after the send. Frames are 0.5 s apart to 12 s, then 1 s apart.

## Top bar

"Bar" is the top `Downloading data ...` help bar over the drawn world. The black load screen before it shows the same text bottom right.

| Case | Command (from) | Reference black / bar | Kuluu bar |
| --- | --- | --- | --- |
| c0 | `!pos ... 100` (248 ref, 230 Kuluu) | 2.0-5.9 / 6.0-12.2 | 6.1 to past 40.6 (capture end) |
| c1 | `!pos ... 100` (already in 100) | 1.5-4.1 / 5.0-12.2 | 5.3-49.7 |
| c2 | `!pos 147 -49.7 116` (no zone) | none / none | none |
| c3 | `!homepoint` (100 to 230) | 2.5-5.7 / 6.0-18.1 | 6.0-17.6 |
| c4 | `!homepoint` (230 to 230) | 7.0-10.2 / 10.5-30.2 | 10.9-28.6 |
| c5 | `!pos ... 100` (230) | 3.0-6.7 / 7.2-24.2 | 5.7-51.6 |

`bar.py` misreads the bright dawn sky of c5 as a bar. The c5 row comes from `c5-back-into-100/strips.png`.

## Answers

- Case 1: the reference shows the bar. It is on screen from 5.0 s to 12.2 s, after a black load from 1.5 s.
  The world is drawn again at about 4.5 s.
- A same-zone home point warp (c4) also shows the black load and the bar, for about 20 s.
- The rule of d72dcae50 ("no top bar on an arrival back into the zone just left") is contradicted by c1 and c4.
  The earlier "reference shows none" sighting had no frames. The reference bar had probably cleared before that look (inferred).

## Observable specification

- Input: a full zone change from the server, also into the current zone.
  Output: the black load with the indicator, then the top bar over the world. The compass returns when the bar ends.
  The reference does not draw the other character while the bar is up.
- Input: a position update without a zone change. Output: no black load and no bar.
- Bar end at the test spot, with no NPC or mob received: 12.2 s, 12.2 s and 24.2 s after the send (c0, c1, c5).
  That is about 6, 7 and 17 s after the world is drawn. It never reached 45 s.
- Bar end with NPCs received (Southern San d'Oria): Kuluu agrees with the reference within 2 s (c3, c4).

## Remaining difference and limits

- Kuluu keeps the bar for about 45 s when no non-PC, non-pet actor arrives (`STREAMING_MAX_SECS` in
  `kuluu/src/view_native/zone_transition.rs`). This is the reported defect. The same-zone move is not its cause.
- What ends the reference bar is not observed. Its duration varied from 6 to 17 s at the same spot.
  A shorter backstop must not cut a late NPC stream (`docs/trial-goldens/zone-arrival-walk-100-to-230-implement-3b15-w15-20261212.json`).
- No golden: `pair_drive.py` has no state path for the bar.
- Both characters were read back at their start positions: Lobbyrone 248 `17.981 -14.5586 99.83`, Lobbykone 230 `159.5 -2 162`.
