# Delivery box: windows under the parcel question

## Return question over the receive box

Scenario: `Delivery box Return question: button tint and help bar while the question is open`.

Observed in the pinned reference (game 30261102_0), zone 249, one parcel in the first cell of the receive box:

- The cursor on Return tints the button. Enter opens `Return this item to sender?` with No marked.
- While the question is open, Take, Drop and Return are plain. The parcel's cell keeps its tint.
- The help bar has no text. It stands empty at first, then fades out by [the general rule](hud-animation-timing.md#empty-help-bar).
- Up and Down keep the choice. Left and Right move it and wrap.

Not observed: the same frames under the Drop question. Kuluu treats it alike.
