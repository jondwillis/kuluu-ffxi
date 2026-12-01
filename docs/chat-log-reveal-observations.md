# Chat log reveal, decay and continuation indent observations (2026-11-30)

Beads: kuluu-next-ncys (reveal), kuluu-next-zdd.43 (wrap indent). Author: implement-3cb8-w37.
No Kuluu code changed in this pass.

## Identity and settings

- Reference: build/reference-november, pin 4cb22de1, baseline profile, game 30261102_0 (FFXiMain.dll d809ebe3...), 1280x720, muted.
  Account svref1111 (Surveyref), private survey server, control port 54350. Launcher: artifacts/w37-chat/ref.py.
- Kuluu: HEAD 211d912c debug build, sha256 e48ebeab9076b5abc067a1628f2eb59690671be9e7f4224400a3573ba1e3392c,
  minimal-ui, 30 FPS, key-drive port 9650. Account svnat1111 (Surveynat).
- Frames: artifacts/w37-chat/ref1/*.png and artifacts/w37-chat/nat2/*.png. Capture times are in each request's shot_at list.
  Sheets were cropped from the bottom-left with artifacts/w37-chat/sheet.py. No SQL rows were changed.

## Reference reveal rule, world view, no menu (ref1)

Lines were printed with chat_send "/echo ..." after the log idled to hidden. Frames were taken once a second.

| Scenario | Rows revealed | Rows over time |
| --- | --- | --- |
| 1 new line (n1) | 1 (the new line only) | 1 row t=1..5 s, hidden from t=6 |
| /online (one line) | 1 | 1 row to about 5 s, hidden from t=6 |
| 2 new lines (n2) | 2 | 2 rows to t=5, 1 row t=6..10, hidden t=11 |
| 6 new lines (n6) | 6, grown over about 0.6 s | 6 rows to t=5, then one row less about every 5 s |
| 1 line with the Region Info map open (m1) | 1 | 1 row t=1..5, hidden from t=6 |
| After zone entry, no new line | 4 rows left of the opening window | 4, 3 (about t=2), 2 (t=7), 1 (t=12), 0 (t=17): 5 s per row |

Rule: each new line adds one row to the rows already shown, up to the window maximum. An idle window drops its oldest row
every 5.1 s (Resize Time default) and is hidden at zero rows. The map does not change it.
This matches the existing ChatPanelDecay rule (lines_arrived, tick).
The earlier w35 observation (4 rows after one line, 2 rows at 9 s; artifacts/w35-pair/ref3) is explained by a window still
decaying after zone entry, not by a reveal of 4 rows. The ncys hypothesis "latest N rows on a new line" is not supported.

Unobserved: effect of chat focus. Enter in the reference targets a mob and "/" opened nothing, so the focus key was not found.

## Kuluu, same scenario (nat2, HEAD 211d912c)

- 1 line (typed "/echo n1 a" through key-drive): 1 row t=0.8..5, hidden from t=6. Matches the reference.
- 2 and 6 lines: not comparable. The second typed line did not reach the log, and the next Enter opened the command menu.
  Key-drive typing of several lines in a row is unreliable. Kuluu also does not treat "/echo" sent as an agent chat
  command (kind 0) as a local echo.

## Continuation indent (zdd.43), stored frames

- ref-sh16 h5.png (Home Point event, Say channel with empty sender): the wrapped part "teleport to other home points."
  starts at the same x as the other event lines. Measured indent: none. The bead text "one-space indent" does not match the pixels.
  The wrap breaks after "use a home point to".
- reference-v28-wrap/95-wrap.png: a player Say line ("Shadecheck : ...") wraps with a two-cell indent; an /echo line wraps with none.
- Working rule to implement: two-cell continuation indent for attributed player chat; none for unattributed lines
  (echo, server and event messages, system). Kuluu now indents every channel except Echo by two cells and reserves two cells at the
  right edge, which also moves the break point one word early.

## Remaining

1. Implement the indent rule by attribution, drop the right reserve, and test break points at the h5 width.
2. Home Point live pair for rows during and after the event (fixture at zone 230, position -84, 1, -66.4).
3. Find the reference chat focus key and observe the focus effect. Add a one-line Kuluu local echo path for repeat trials.

## Kuluu implementation and checks (2026-12-01, branch cf72-chat)

- chat_panel: later-line indent is two cells for attributed player chat (non-empty sender on Say, Shout, Yell, Tell, Party, Linkshell,
  Unity, Emote, Other) and none otherwise. The right reserve now equals the row's indent, so unattributed lines break at the full width.
  Attributed lines keep the reserve because shifted later lines would otherwise overflow; the reference break for them is unobserved.
- Key-drive `{"echo":"text"}` prints one local Echo line (reliable path for reveal trials).
- Typing several `/echo` lines works with at least 1 s between lines. Each Enter also fires the target action ("Target out of range.")
  when a target is set. The earlier failure was most likely Enter sent before the chat line closed.
- Kuluu binary 17b03b79... (artifacts/cf72-chat/binary.sha256), minimal-ui, 1280x720, account Cleanup on xi-trial.
  N=2: 2 rows t=0..5, 1 row t=6..10, hidden t=11. N=6: 6 rows to t=5, one row less about every 5 s, hidden near t=31.
  Both match ref1. Wrap frames: artifacts/cf72-chat/wrap (Say indented, Echo not).
- Unobserved: reference chat focus key; Home Point live pair (zone 230).
